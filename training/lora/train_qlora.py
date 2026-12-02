"""QLoRA fine-tuning for Qwen3-4B on Pulsar chat data.

The heavy imports happen only for a real run. `--dry-run` validates the JSONL
with the standard library and does not touch the model.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TRAINING = ROOT / "training"


def read_rows(path: Path) -> list[dict]:
    rows = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        try:
            row = json.loads(line)
        except json.JSONDecodeError as error:
            raise SystemExit(f"{path}:{number}: invalid JSON: {error}") from error
        messages = row.get("messages")
        if not isinstance(messages, list) or len(messages) < 2:
            raise SystemExit(f"{path}:{number}: expected at least two messages")
        roles = [message.get("role") for message in messages]
        if "user" not in roles or "assistant" not in roles:
            raise SystemExit(f"{path}:{number}: expected user and assistant roles")
        if not isinstance(messages[-1].get("content"), str):
            raise SystemExit(f"{path}:{number}: last message has no text")
        rows.append(row)
    return rows


def dry_run(path: Path, limit: int) -> None:
    rows = read_rows(path)
    if limit:
        rows = rows[:limit]
    assistant_chars = [len(row["messages"][-1]["content"]) for row in rows]
    sessions = {row.get("meta", {}).get("session_id") for row in rows}
    print(
        json.dumps(
            {
                "file": str(path),
                "pairs": len(rows),
                "sessions": len({item for item in sessions if item}),
                "assistant_chars_min": min(assistant_chars) if assistant_chars else 0,
                "assistant_chars_max": max(assistant_chars) if assistant_chars else 0,
                "assistant_chars_avg": round(sum(assistant_chars) / max(1, len(assistant_chars))),
            },
            ensure_ascii=False,
            indent=2,
        )
    )
    if rows:
        sample = rows[0]["messages"][-1]["content"]
        print("--- sample assistant ---")
        print(sample[:400].replace("\n", " "))


def train(args: argparse.Namespace) -> None:
    import torch
    from datasets import Dataset
    from peft import LoraConfig, get_peft_model, prepare_model_for_kbit_training
    from transformers import (
        AutoModelForCausalLM,
        AutoTokenizer,
        BitsAndBytesConfig,
        Trainer,
        TrainingArguments,
    )

    rows = read_rows(args.data)
    if args.limit:
        rows = rows[: args.limit]
    out_dir = args.out.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    system = None
    if args.system_file:
        system = args.system_file.read_text(encoding="utf-8").strip()

    tokenizer = AutoTokenizer.from_pretrained(args.model, trust_remote_code=True)
    if tokenizer.pad_token is None:
        tokenizer.pad_token = tokenizer.eos_token

    bf16 = torch.cuda.is_available() and torch.cuda.is_bf16_supported()
    compute_dtype = torch.bfloat16 if bf16 else torch.float16
    quantization = BitsAndBytesConfig(
        load_in_4bit=True,
        bnb_4bit_quant_type="nf4",
        bnb_4bit_use_double_quant=True,
        bnb_4bit_compute_dtype=compute_dtype,
    )

    load_kwargs: dict = {
        "quantization_config": quantization,
        "trust_remote_code": True,
    }
    if args.max_gpu_gb > 0:
        load_kwargs["device_map"] = "auto"
        load_kwargs["max_memory"] = {
            0: f"{args.max_gpu_gb}GiB",
            "cpu": f"{args.cpu_ram_gb}GiB",
        }
    else:
        load_kwargs["device_map"] = {"": 0}

    model = AutoModelForCausalLM.from_pretrained(args.model, **load_kwargs)
    model = prepare_model_for_kbit_training(model, use_gradient_checkpointing=True)
    model.config.use_cache = False

    lora = LoraConfig(
        r=args.lora_r,
        lora_alpha=args.lora_alpha,
        lora_dropout=0.05,
        bias="none",
        task_type="CAUSAL_LM",
        target_modules=[
            "q_proj", "k_proj", "v_proj", "o_proj",
            "gate_proj", "up_proj", "down_proj",
        ],
    )
    model = get_peft_model(model, lora)
    model.print_trainable_parameters()

    def encode(row: dict) -> dict:
        messages = list(row["messages"])
        if system and not any(item.get("role") == "system" for item in messages):
            messages.insert(0, {"role": "system", "content": system})
        text = tokenizer.apply_chat_template(
            messages, tokenize=False, add_generation_prompt=False
        )
        encoded = tokenizer(
            text,
            truncation=True,
            max_length=args.max_seq_len,
            add_special_tokens=False,
        )
        input_ids = encoded["input_ids"]
        labels = list(input_ids)

        answer = row["messages"][-1]["content"]
        position = text.rfind(answer)
        if position > 0:
            prefix_ids = tokenizer(
                text[:position], add_special_tokens=False
            )["input_ids"]
            for index in range(min(len(prefix_ids), len(labels))):
                labels[index] = -100
        return {"input_ids": input_ids, "labels": labels}

    dataset = Dataset.from_list(rows).map(
        encode,
        remove_columns=Dataset.from_list(rows).column_names,
        desc="tokenizing",
    )

    class Collator:
        def __call__(self, features: list[dict]) -> dict:
            width = max(len(item["input_ids"]) for item in features)
            input_ids = torch.full((len(features), width), tokenizer.pad_token_id, dtype=torch.long)
            labels = torch.full((len(features), width), -100, dtype=torch.long)
            attention = torch.zeros((len(features), width), dtype=torch.long)
            for row, item in enumerate(features):
                length = len(item["input_ids"])
                input_ids[row, :length] = torch.tensor(item["input_ids"], dtype=torch.long)
                labels[row, :length] = torch.tensor(item["labels"], dtype=torch.long)
                attention[row, :length] = 1
            return {"input_ids": input_ids, "attention_mask": attention, "labels": labels}

    training_args = TrainingArguments(
        output_dir=str(out_dir),
        per_device_train_batch_size=args.batch,
        gradient_accumulation_steps=args.grad_accum,
        num_train_epochs=args.epochs,
        learning_rate=args.lr,
        lr_scheduler_type="cosine",
        warmup_ratio=0.03,
        logging_steps=10,
        save_strategy="epoch",
        save_total_limit=2,
        bf16=bf16,
        fp16=not bf16,
        gradient_checkpointing=True,
        gradient_checkpointing_kwargs={"use_reentrant": False},
        optim="paged_adamw_8bit",
        report_to="none",
        remove_unused_columns=False,
        dataloader_pin_memory=False,
        seed=args.seed,
    )

    trainer = Trainer(
        model=model,
        args=training_args,
        train_dataset=dataset,
        data_collator=Collator(),
        processing_class=tokenizer,
    )
    trainer.train()
    model.save_pretrained(out_dir)
    tokenizer.save_pretrained(out_dir)
    print(f"adapter saved to {out_dir}")


def main() -> None:
    parser = argparse.ArgumentParser(description="QLoRA fine-tuning for Pulsar")
    parser.add_argument("--model", default="Qwen/Qwen3-4B-Instruct-2507")
    parser.add_argument("--data", type=Path, default=TRAINING / "data" / "lora" / "pulsar-chats.jsonl")
    parser.add_argument("--out", type=Path, default=TRAINING / "runs" / "lora-qwen3-4b")
    parser.add_argument("--system-file", type=Path, default=None)
    parser.add_argument("--max-seq-len", type=int, default=2048)
    parser.add_argument("--batch", type=int, default=1)
    parser.add_argument("--grad-accum", type=int, default=8)
    parser.add_argument("--epochs", type=float, default=1.0)
    parser.add_argument("--lr", type=float, default=1e-4)
    parser.add_argument("--lora-r", type=int, default=16)
    parser.add_argument("--lora-alpha", type=int, default=32)
    parser.add_argument("--max-gpu-gb", type=float, default=0.0)
    parser.add_argument("--cpu-ram-gb", type=int, default=24)
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    if not args.data.is_file():
        raise SystemExit(f"data not found: {args.data}")
    if args.dry_run:
        dry_run(args.data, args.limit)
        return
    train(args)


if __name__ == "__main__":
    main()
