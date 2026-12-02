"""SentencePiece tokenizer for Pulsar-Scout.

Byte-level BPE from `tokenizers` works for PyTorch but llama.cpp's converter
expects either a recognized BPE pre-tokenizer or a SentencePiece model.
SentencePiece keeps the export path native and stable.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import sentencepiece as spm


def train_tokenizer(corpus_path: Path, out_dir: Path, vocab_size: int = 4096) -> spm.SentencePieceProcessor:
    out_dir.mkdir(parents=True, exist_ok=True)
    prefix = out_dir / "tokenizer"

    spm.SentencePieceTrainer.train(
        input=str(corpus_path),
        model_prefix=str(prefix),
        vocab_size=vocab_size,
        model_type="bpe",
        character_coverage=1.0,
        bos_id=1,
        eos_id=2,
        unk_id=0,
        pad_id=3,
        bos_piece="<s>",
        eos_piece="</s>",
        unk_piece="<unk>",
        pad_piece="<pad>",
        byte_fallback=True,
        split_digits=True,
        allow_whitespace_only_pieces=True,
        remove_extra_whitespaces=False,
        normalization_rule_name="identity",
        hard_vocab_limit=False,
        minloglevel=2,
    )

    config = {
        "tokenizer_class": "LlamaTokenizer",
        "model_max_length": 512,
        "bos_token": "<s>",
        "eos_token": "</s>",
        "unk_token": "<unk>",
        "pad_token": "<pad>",
        "add_bos_token": True,
        "add_eos_token": False,
        "clean_up_tokenization_spaces": False,
    }
    (out_dir / "tokenizer_config.json").write_text(
        json.dumps(config, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    (out_dir / "special_tokens_map.json").write_text(
        json.dumps(
            {
                "bos_token": "<s>",
                "eos_token": "</s>",
                "unk_token": "<unk>",
                "pad_token": "<pad>",
            },
            ensure_ascii=False,
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )

    processor = spm.SentencePieceProcessor(model_file=str(prefix) + ".model")
    return processor


def main() -> None:
    parser = argparse.ArgumentParser(description="Train the Scout SentencePiece tokenizer")
    parser.add_argument("--corpus", type=Path, default=Path("data/scout/corpus.txt"))
    parser.add_argument("--out", type=Path, default=Path("data/scout/tokenizer"))
    parser.add_argument("--vocab", type=int, default=4096)
    args = parser.parse_args()

    processor = train_tokenizer(args.corpus, args.out, args.vocab)
    sample = "Vulkan или CUDA для llama.cpp на GTX 1650"
    ids = processor.encode(sample, out_type=int)
    print(f"vocab={processor.get_piece_size()} dir={args.out.resolve()}")
    print(f"pieces={processor.encode(sample, out_type=str)}")
    print(f"roundtrip={processor.decode(ids)!r}")


if __name__ == "__main__":
    main()
