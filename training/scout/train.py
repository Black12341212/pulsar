"""Train the tiny Pulsar-Scout planner from scratch.

Contract:
    <bos>### Задача
    <question>
    ### План
    ["<query>", "<query>", "<query>"]<eos>

The original question is prepended by the pipeline, so the model returns
only additional queries. BOS/EOS are added as token ids: SentencePiece does
not parse literal special pieces in input text. This is a baseline trainer,
not a chatbot.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import shutil
import time
from pathlib import Path

import sentencepiece as spm
import torch
from torch.utils.data import DataLoader, Dataset
from transformers import LlamaConfig, LlamaForCausalLM

from .dataset import materialize
from .tokenizer import train_tokenizer

ROOT = Path(__file__).resolve().parents[2]
TRAINING = ROOT / "training"

PROMPT_TEMPLATE = "### Задача\n{question}\n### План\n"
FULL_TEMPLATE = PROMPT_TEMPLATE + "{target}"


class PlanDataset(Dataset):
    def __init__(self, path: Path, processor: spm.SentencePieceProcessor, max_len: int) -> None:
        self.rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
        self.processor = processor
        self.max_len = max_len

    def __len__(self) -> int:
        return len(self.rows)

    def __getitem__(self, index: int) -> dict:
        row = self.rows[index]
        target = json.dumps(row["queries"], ensure_ascii=False)
        prompt = PROMPT_TEMPLATE.format(question=row["question"].strip())
        full = FULL_TEMPLATE.format(question=row["question"].strip(), target=target)

        bos = self.processor.bos_id()
        eos = self.processor.eos_id()
        prompt_ids = [bos] + self.processor.encode(prompt, out_type=int)
        input_ids = [bos] + self.processor.encode(full, out_type=int) + [eos]
        input_ids = input_ids[: self.max_len]
        if input_ids[-1] != eos:
            input_ids[-1] = eos
        if len(input_ids) < 2:
            raise ValueError(f"example too short: {row['question']!r}")

        if len(prompt_ids) >= len(input_ids):
            prompt_ids = prompt_ids[: max(1, len(input_ids) // 2)]

        labels = list(input_ids)
        for position in range(min(len(prompt_ids), len(labels))):
            labels[position] = -100

        return {"input_ids": input_ids, "labels": labels}


class Collator:
    def __init__(self, pad_id: int) -> None:
        self.pad_id = pad_id

    def __call__(self, batch: list[dict]) -> dict:
        width = max(len(item["input_ids"]) for item in batch)
        input_ids = torch.full((len(batch), width), self.pad_id, dtype=torch.long)
        labels = torch.full((len(batch), width), -100, dtype=torch.long)
        attention = torch.zeros((len(batch), width), dtype=torch.long)

        for row, item in enumerate(batch):
            length = len(item["input_ids"])
            input_ids[row, :length] = torch.tensor(item["input_ids"], dtype=torch.long)
            labels[row, :length] = torch.tensor(item["labels"], dtype=torch.long)
            attention[row, :length] = 1

        return {"input_ids": input_ids, "attention_mask": attention, "labels": labels}


def _make_scheduler(optimizer, total_steps: int):
    warmup = max(1, int(total_steps * 0.05))

    def factor(step: int) -> float:
        if step < warmup:
            return step / warmup
        progress = (step - warmup) / max(1, total_steps - warmup)
        return max(0.05, 0.5 * (1.0 + math.cos(math.pi * progress)))

    return torch.optim.lr_scheduler.LambdaLR(optimizer, factor)


def _evaluate(model, loader, device, dtype) -> float:
    model.eval()
    total_loss = 0.0
    total_rows = 0
    with torch.inference_mode():
        for batch in loader:
            batch = {key: value.to(device) for key, value in batch.items()}
            with torch.autocast(device_type=device.type, dtype=dtype, enabled=device.type == "cuda"):
                output = model(**batch)
            rows = batch["input_ids"].shape[0]
            total_loss += float(output.loss.item()) * rows
            total_rows += rows
    model.train()
    return total_loss / max(1, total_rows)


def main() -> None:
    parser = argparse.ArgumentParser(description="Train Pulsar-Scout")
    parser.add_argument("--data", type=Path, default=TRAINING / "data" / "scout")
    parser.add_argument("--out", type=Path, default=TRAINING / "runs" / "scout")
    parser.add_argument("--count", type=int, default=8000, help="examples if the dataset is missing")
    parser.add_argument("--vocab", type=int, default=4096)
    parser.add_argument("--hidden", type=int, default=256)
    parser.add_argument("--intermediate", type=int, default=640)
    parser.add_argument("--layers", type=int, default=4)
    parser.add_argument("--heads", type=int, default=8)
    parser.add_argument("--kv-heads", type=int, default=4)
    parser.add_argument("--max-len", type=int, default=512)
    parser.add_argument("--batch", type=int, default=16)
    parser.add_argument("--grad-accum", type=int, default=2)
    parser.add_argument("--epochs", type=int, default=3)
    parser.add_argument("--lr", type=float, default=3e-4)
    parser.add_argument("--weight-decay", type=float, default=0.1)
    parser.add_argument("--max-steps", type=int, default=0)
    parser.add_argument("--log-every", type=int, default=20)
    parser.add_argument("--threads", type=int, default=0)
    parser.add_argument("--device", choices=["auto", "cpu", "cuda"], default="auto")
    parser.add_argument("--smoke", action="store_true", help="tiny config for an end-to-end check")
    parser.add_argument("--seed", type=int, default=42)
    args = parser.parse_args()

    data_dir = args.data.resolve()
    out_dir = args.out.resolve()

    if args.smoke:
        args.hidden = 128
        args.intermediate = 256
        args.layers = 2
        args.heads = 4
        args.kv_heads = 2
        args.max_len = 256
        args.batch = 8
        args.grad_accum = 1
        args.epochs = 1
        args.lr = 1e-3
        args.max_steps = args.max_steps or 40
        args.count = min(args.count, 400)

    torch.manual_seed(args.seed)
    if args.threads > 0:
        torch.set_num_threads(args.threads)

    if not (data_dir / "train.jsonl").is_file():
        stats = materialize(data_dir, args.count, args.seed)
        print(f"dataset: {json.dumps(stats, ensure_ascii=False)}")

    tokenizer_dir = data_dir / "tokenizer"
    if not (tokenizer_dir / "tokenizer.model").is_file():
        print("tokenizer: training a new SentencePiece model")
        train_tokenizer(data_dir / "corpus.txt", tokenizer_dir, args.vocab)

    processor = spm.SentencePieceProcessor(model_file=str(tokenizer_dir / "tokenizer.model"))
    train_set = PlanDataset(data_dir / "train.jsonl", processor, args.max_len)
    val_set = PlanDataset(data_dir / "val.jsonl", processor, args.max_len)
    collator = Collator(processor.pad_id())

    device = torch.device("cpu")
    if args.device in ("auto", "cuda") and torch.cuda.is_available():
        device = torch.device("cuda")
    elif args.device == "cuda":
        raise SystemExit("CUDA requested but torch.cuda.is_available() is false")

    dtype = torch.float32
    if device.type == "cuda":
        dtype = torch.bfloat16 if torch.cuda.is_bf16_supported() else torch.float16

    config = LlamaConfig(
        vocab_size=processor.get_piece_size(),
        hidden_size=args.hidden,
        intermediate_size=args.intermediate,
        num_hidden_layers=args.layers,
        num_attention_heads=args.heads,
        num_key_value_heads=args.kv_heads,
        max_position_embeddings=args.max_len,
        rms_norm_eps=1e-5,
        rope_theta=10000.0,
        tie_word_embeddings=True,
        bos_token_id=processor.bos_id(),
        eos_token_id=processor.eos_id(),
        pad_token_id=processor.pad_id(),
    )
    model = LlamaForCausalLM(config).to(device)
    parameters = sum(parameter.numel() for parameter in model.parameters())

    loader = DataLoader(
        train_set,
        batch_size=args.batch,
        shuffle=True,
        collate_fn=collator,
        drop_last=False,
        num_workers=0,
    )
    val_loader = DataLoader(
        val_set,
        batch_size=max(1, args.batch),
        shuffle=False,
        collate_fn=collator,
        num_workers=0,
    )

    steps_per_epoch = math.ceil(len(loader) / args.grad_accum)
    total_steps = steps_per_epoch * args.epochs
    if args.max_steps > 0:
        total_steps = min(total_steps, args.max_steps)

    optimizer = torch.optim.AdamW(
        model.parameters(), lr=args.lr, betas=(0.9, 0.95), weight_decay=args.weight_decay
    )
    scheduler = _make_scheduler(optimizer, total_steps)
    optimizer.zero_grad(set_to_none=True)

    print(
        json.dumps(
            {
                "device": str(device),
                "params": parameters,
                "train": len(train_set),
                "val": len(val_set),
                "steps": total_steps,
                "vocab": processor.get_piece_size(),
            },
            ensure_ascii=False,
        )
    )

    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "prompt_template.txt").write_text(PROMPT_TEMPLATE, encoding="utf-8")

    model.train()
    global_step = 0
    tokens_seen = 0
    started = time.time()
    last_log = started
    last_tokens = 0
    running_loss = 0.0
    running_count = 0
    stopped = False

    for epoch in range(args.epochs):
        for batch_index, batch in enumerate(loader):
            batch = {key: value.to(device) for key, value in batch.items()}
            tokens_seen += int(batch["attention_mask"].sum().item())

            with torch.autocast(device_type=device.type, dtype=dtype, enabled=device.type == "cuda"):
                output = model(**batch)
            loss = output.loss / args.grad_accum
            loss.backward()

            running_loss += float(output.loss.item())
            running_count += 1

            if (batch_index + 1) % args.grad_accum == 0:
                torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
                optimizer.step()
                scheduler.step()
                optimizer.zero_grad(set_to_none=True)
                global_step += 1

                if global_step % args.log_every == 0 or global_step == 1:
                    now = time.time()
                    elapsed = max(1e-6, now - last_log)
                    rate = (tokens_seen - last_tokens) / elapsed
                    print(
                        f"step {global_step}/{total_steps} "
                        f"loss {running_loss / max(1, running_count):.4f} "
                        f"lr {scheduler.get_last_lr()[0]:.2e} "
                        f"tok/s {rate:.0f}"
                    )
                    last_log = now
                    last_tokens = tokens_seen
                    running_loss = 0.0
                    running_count = 0

                if args.max_steps and global_step >= args.max_steps:
                    stopped = True
                    break

        if stopped:
            break

    if global_step == 0:
        raise SystemExit("no optimizer steps completed; check batch size and data")

    val_loss = _evaluate(model, val_loader, device, dtype)
    model.save_pretrained(out_dir)
    for name in ("tokenizer.model", "tokenizer.vocab", "tokenizer_config.json", "special_tokens_map.json"):
        source = tokenizer_dir / name
        if source.is_file():
            shutil.copy2(source, out_dir / name)

    meta = {
        "config": {
            "vocab_size": processor.get_piece_size(),
            "hidden_size": args.hidden,
            "intermediate_size": args.intermediate,
            "num_hidden_layers": args.layers,
            "num_attention_heads": args.heads,
            "num_key_value_heads": args.kv_heads,
            "max_position_embeddings": args.max_len,
        },
        "parameters": parameters,
        "steps": global_step,
        "tokens": tokens_seen,
        "val_loss": val_loss,
        "train_seconds": round(time.time() - started, 1),
        "smoke": args.smoke,
    }
    (out_dir / "training_meta.json").write_text(
        json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps(meta, ensure_ascii=False, indent=2))
    print(f"saved to {out_dir}")


if __name__ == "__main__":
    main()
