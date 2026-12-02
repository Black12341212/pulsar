"""Evaluate a Scout checkpoint on the held-out split."""

from __future__ import annotations

import argparse
import json
import re
from pathlib import Path

import sentencepiece as spm
import torch
from transformers import LlamaForCausalLM

from .train import PROMPT_TEMPLATE, ROOT, TRAINING

ARRAY_RE = re.compile(r"\[[\s\S]*\]")


def parse_plan(text: str) -> list[str] | None:
    match = ARRAY_RE.search(text)
    if not match:
        return None
    try:
        value = json.loads(match.group(0))
    except json.JSONDecodeError:
        return None
    if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
        return None
    return [item.strip() for item in value if item.strip()]


def content_tokens(text: str) -> set[str]:
    words = re.findall(r"[A-Za-zА-Яа-яЁё0-9_+.-]{4,}", text.lower())
    stop = {
        "какой", "какая", "какие", "почему", "зачем", "чтобы", "можно", "нужно",
        "лучше", "выбрать", "сравни", "расскажи", "объясни", "помоги", "разобраться",
        "работает", "стоит", "какие", "характеристики", "настроить", "установить",
    }
    return {word for word in words if word not in stop}


def main() -> None:
    parser = argparse.ArgumentParser(description="Evaluate Pulsar-Scout")
    parser.add_argument("--run", type=Path, default=TRAINING / "runs" / "scout-smoke")
    parser.add_argument("--data", type=Path, default=TRAINING / "data" / "scout")
    parser.add_argument("--split", default="test")
    parser.add_argument("--limit", type=int, default=30)
    parser.add_argument("--max-new", type=int, default=96)
    parser.add_argument("--device", choices=["auto", "cpu", "cuda"], default="auto")
    parser.add_argument("--out", type=Path, default=None)
    args = parser.parse_args()

    run_dir = args.run.resolve()
    data_dir = args.data.resolve()
    out_path = args.out or (run_dir / "eval.json")

    tokenizer = spm.SentencePieceProcessor(model_file=str(run_dir / "tokenizer.model"))
    model = LlamaForCausalLM.from_pretrained(run_dir)

    device = torch.device("cpu")
    if args.device in ("auto", "cuda") and torch.cuda.is_available():
        device = torch.device("cuda")
    model.to(device).eval()

    template_path = run_dir / "prompt_template.txt"
    template = template_path.read_text(encoding="utf-8") if template_path.is_file() else PROMPT_TEMPLATE

    rows = [
        json.loads(line)
        for line in (data_dir / f"{args.split}.jsonl").read_text(encoding="utf-8").splitlines()
        if line.strip()
    ][: args.limit]

    results = []
    special_ids = {
        tokenizer.bos_id(),
        tokenizer.eos_id(),
        tokenizer.pad_id(),
        tokenizer.unk_id(),
    }
    for row in rows:
        prompt = template.format(question=row["question"].strip())
        prompt_ids = [tokenizer.bos_id()] + tokenizer.encode(prompt, out_type=int)
        input_ids = torch.tensor([prompt_ids], dtype=torch.long, device=device)
        attention_mask = torch.ones_like(input_ids)
        with torch.inference_mode():
            generated = model.generate(
                input_ids=input_ids,
                attention_mask=attention_mask,
                max_new_tokens=args.max_new,
                do_sample=False,
                eos_token_id=tokenizer.eos_id(),
                pad_token_id=tokenizer.pad_id(),
            )
        new_tokens = [
            token
            for token in generated[0][input_ids.shape[1] :].tolist()
            if token not in special_ids
        ]
        text = tokenizer.decode(new_tokens).strip()
        parsed = parse_plan(text)
        expected = content_tokens(row["question"])
        hit = bool(parsed) and any(expected & content_tokens(query) for query in parsed)
        results.append(
            {
                "question": row["question"],
                "target": row["queries"],
                "raw": text,
                "parsed": parsed,
                "json_ok": parsed is not None,
                "queries_ok": bool(parsed) and 2 <= len(parsed) <= 3,
                "unique_ok": bool(parsed) and len(set(parsed)) == len(parsed),
                "entity_ok": hit,
            }
        )

    total = max(1, len(results))
    summary = {
        "run": str(run_dir),
        "split": args.split,
        "examples": len(results),
        "json_ok": sum(item["json_ok"] for item in results) / total,
        "queries_ok": sum(item["queries_ok"] for item in results) / total,
        "unique_ok": sum(item["unique_ok"] for item in results) / total,
        "entity_ok": sum(item["entity_ok"] for item in results) / total,
    }
    out_path.write_text(
        json.dumps({"summary": summary, "items": results}, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )

    print(json.dumps(summary, ensure_ascii=False, indent=2))
    for item in results[:5]:
        print("---")
        print("Q:", item["question"])
        print("T:", item["target"])
        print("G:", item["raw"].replace("\n", " ")[:240])
    print(f"written to {out_path}")


if __name__ == "__main__":
    main()
