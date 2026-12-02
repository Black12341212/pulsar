"""Synthetic data for the Pulsar-Scout query planner.

The model learns a narrow contract:

    <bos>### Задача
    <вопрос>
    ### План
    ["<запрос>", "<запрос>", "<запрос>"]<eos>

The original question is prepended by the pipeline, so Scout returns only
additional queries. Templates are deliberately repetitive. They give a clean
baseline and a working training loop; real questions must replace them before
shipping.
"""

from __future__ import annotations

import argparse
import json
import random
from collections import Counter
from pathlib import Path

TECH = [
    "Vulkan", "CUDA", "llama.cpp", "Qwen3-4B", "Tauri", "WebView2", "Docker",
    "Kubernetes", "PostgreSQL", "SQLite", "FTS5", "Rust", "Python", "PyTorch",
    "GGUF", "LoRA", "QLoRA", "RAG", "WebAssembly", "React", "Zustand", "Vite",
    "Windows 11", "Linux", "WSL2", "Git", "Nginx", "Redis", "FFmpeg",
    "OpenAI API", "Ollama", "Hugging Face", "CUDA Toolkit", "Vulkan SDK",
    "MSVC", "CMake", "Ninja", "DirectML", "ROCm", "Metal", "AVX2", "SIMD",
]

PRODUCT = [
    "GTX 1650", "RTX 4060", "RTX 4070 Super", "Radeon RX 7600", "Steam Deck OLED",
    "Raspberry Pi 5", "MacBook Air M3", "iPhone 15", "ThinkPad X1 Carbon",
    "Samsung 990 Pro", "WD Black SN850X", "Ryzen 5 5600", "Intel i5-12400",
    "Logitech MX Master 3S", "Keychron K2", "Framework Laptop 13",
]

CONCEPT = [
    "квантование моделей", "контекстное окно", "Flash Attention", "RoPE",
    "дистилляция знаний", "дообучение LoRA", "поисковый индекс", "RRF",
    "эмбеддинги", "токенизация", "инференс на CPU", "кэш KV",
    "промпт-инжиниринг", "переранжирование", "гибридный поиск",
]

HANDWRITTEN = [
    (
        "Vulkan или CUDA для llama.cpp на GTX 1650: что выбрать и почему?",
        [
            "llama.cpp Vulkan GTX 1650 производительность",
            "llama.cpp CUDA GTX 1650 сравнение",
            "GTX 1650 Vulkan CUDA бенчмарк",
        ],
    ),
    (
        "Что нового в llama.cpp за неделю",
        [
            "llama.cpp последний релиз",
            "llama.cpp changelog",
            "llama.cpp новые возможности",
        ],
    ),
    (
        "Как устроен пульсар",
        [
            "пульсар астрономия строение",
            "нейтронная звезда магнитное поле",
            "пульсар излучение механизм",
        ],
    ),
    (
        "План недели в Испании без машины",
        [
            "Испания маршрут на неделю поездом",
            "Испания без автомобиля что посмотреть",
            "Испания транспорт между городами",
        ],
    ),
    (
        "Сколько естественных спутников у Марса?",
        [
            "Марс количество спутников",
            "Фобос и Деймос характеристики",
            "Марс спутники орбита",
        ],
    ),
    (
        "Почему llama-server не видит Vulkan на Windows?",
        [
            "llama.cpp Vulkan Windows ошибка",
            "llama-server Vulkan device not found",
            "Vulkan драйвер Windows llama.cpp",
        ],
    ),
    (
        "Сравни Q4_K_M и Q8_0 для Qwen3-4B",
        [
            "Q4_K_M Q8_0 качество скорость",
            "квантование GGUF сравнение форматов",
            "Q4_K_M perplexity",
        ],
    ),
    (
        "Как добавить цитаты в ответ локальной модели?",
        [
            "RAG цитаты источники промпт",
            "нумерация источников в ответе LLM",
            "проверка цитат LLM",
        ],
    ),
]


def _definition(rng: random.Random, entity: str) -> tuple[str, list[str]]:
    question = rng.choice(
        [
            f"Что такое {entity} и как это работает?",
            f"Объясни, что такое {entity}",
            f"Расскажи про {entity}",
            f"Что важно знать о {entity}?",
            f"Помоги разобраться: {entity}",
        ]
    )
    return question, [
        f"{entity} принцип работы",
        f"{entity} примеры использования",
        f"{entity} применение",
    ]


def _compare(rng: random.Random, left: str, right: str) -> tuple[str, list[str]]:
    question = rng.choice(
        [
            f"{left} или {right}: что выбрать?",
            f"Сравни {left} и {right}",
            f"Чем отличается {left} от {right}?",
            f"Что лучше для моей задачи: {left} или {right}?",
        ]
    )
    return question, [
        f"{left} vs {right} сравнение",
        f"{left} {right} отличия",
        f"{left} {right} бенчмарк",
    ]


def _howto(rng: random.Random, entity: str) -> tuple[str, list[str]]:
    question = rng.choice(
        [
            f"Как настроить {entity}?",
            f"Как установить {entity}?",
            f"Как подключить {entity}?",
            f"Пошагово: как запустить {entity}?",
        ]
    )
    return question, [f"{entity} настройка", f"{entity} документация", f"{entity} примеры"]


def _price(rng: random.Random, entity: str) -> tuple[str, list[str]]:
    question = rng.choice(
        [f"Сколько стоит {entity}?", f"Какая цена у {entity}?", f"Где купить {entity}?"]
    )
    return question, [f"{entity} цена", f"{entity} купить", f"{entity} отзывы"]


def _news(rng: random.Random, entity: str) -> tuple[str, list[str]]:
    question = rng.choice(
        [
            f"Что нового в {entity}?",
            f"Какие последние новости про {entity}?",
            f"Что изменилось в {entity} за последний год?",
        ]
    )
    return question, [f"{entity} новости", f"{entity} релиз", f"{entity} обновление"]


def _specs(rng: random.Random, entity: str) -> tuple[str, list[str]]:
    question = rng.choice(
        [
            f"Какие характеристики у {entity}?",
            f"Дай характеристики {entity}",
            f"Какие параметры у {entity}?",
        ]
    )
    return question, [f"{entity} характеристики", f"{entity} обзор", f"{entity} цена"]


def _troubleshoot(rng: random.Random, entity: str) -> tuple[str, list[str]]:
    question = rng.choice(
        [
            f"Почему не работает {entity}?",
            f"{entity} выдаёт ошибку, что делать?",
            f"Как исправить ошибку в {entity}?",
        ]
    )
    return question, [f"{entity} ошибка решение", f"{entity} troubleshooting", f"{entity} логи"]


def _review(rng: random.Random, entity: str) -> tuple[str, list[str]]:
    question = rng.choice(
        [f"{entity}: стоит ли покупать?", f"Что говорят о {entity}?", f"Плюсы и минусы {entity}"]
    )
    return question, [f"{entity} отзывы", f"{entity} плюсы минусы", f"{entity} альтернативы"]


FAMILIES = {
    "tech": ["definition", "compare", "howto", "news", "specs", "troubleshoot"],
    "product": ["definition", "compare", "price", "news", "specs", "troubleshoot", "review"],
    "concept": ["definition", "compare", "howto"],
}


def _make_one(rng: random.Random) -> tuple[str, list[str]]:
    if rng.random() < 0.12:
        return rng.choice(HANDWRITTEN)

    kind = rng.choices(["tech", "product", "concept"], weights=[0.5, 0.3, 0.2], k=1)[0]
    pool = {"tech": TECH, "product": PRODUCT, "concept": CONCEPT}[kind]
    family = rng.choice(FAMILIES[kind])
    entity = rng.choice(pool)

    if family == "definition":
        return _definition(rng, entity)
    if family == "compare":
        other = rng.choice([item for item in pool if item != entity])
        return _compare(rng, entity, other)
    if family == "howto":
        return _howto(rng, entity)
    if family == "price":
        return _price(rng, entity)
    if family == "news":
        return _news(rng, entity)
    if family == "specs":
        return _specs(rng, entity)
    if family == "troubleshoot":
        return _troubleshoot(rng, entity)
    return _review(rng, entity)


def build_examples(count: int, seed: int = 42) -> list[dict]:
    rng = random.Random(seed)
    seen: set[str] = set()
    examples: list[dict] = []
    attempts = 0
    limit = count * 40

    while len(examples) < count and attempts < limit:
        attempts += 1
        question, queries = _make_one(rng)
        question = " ".join(question.split())
        if question in seen:
            continue
        unique: list[str] = []
        for query in queries:
            query = " ".join(query.split())
            if query and query not in unique:
                unique.append(query)
        if len(unique) < 3:
            continue
        seen.add(question)
        examples.append({"question": question, "queries": unique[:3]})

    if len(examples) < count:
        raise RuntimeError(f"only {len(examples)} unique examples from {attempts} attempts")
    return examples


def split_examples(
    examples: list[dict], val_ratio: float = 0.05, test_ratio: float = 0.05, seed: int = 42
) -> tuple[list[dict], list[dict], list[dict]]:
    data = list(examples)
    random.Random(seed).shuffle(data)
    test_size = max(1, int(len(data) * test_ratio))
    val_size = max(1, int(len(data) * val_ratio))
    test = data[:test_size]
    val = data[test_size : test_size + val_size]
    train = data[test_size + val_size :]
    return train, val, test


def _write_jsonl(path: Path, rows: list[dict]) -> None:
    with path.open("w", encoding="utf-8", newline="\n") as handle:
        for row in rows:
            handle.write(json.dumps(row, ensure_ascii=False) + "\n")


def materialize(out_dir: Path, count: int, seed: int = 42) -> dict:
    examples = build_examples(count, seed)
    train, val, test = split_examples(examples, seed=seed)
    out_dir.mkdir(parents=True, exist_ok=True)

    _write_jsonl(out_dir / "train.jsonl", train)
    _write_jsonl(out_dir / "val.jsonl", val)
    _write_jsonl(out_dir / "test.jsonl", test)

    corpus_lines: list[str] = []
    families: Counter[str] = Counter()
    for row in examples:
        corpus_lines.append(row["question"])
        corpus_lines.extend(row["queries"])
        families[row["question"].split("?")[0].split(":")[0][:40]] += 1
    (out_dir / "corpus.txt").write_text("\n".join(corpus_lines) + "\n", encoding="utf-8")

    stats = {
        "total": len(examples),
        "train": len(train),
        "val": len(val),
        "test": len(test),
        "corpus_lines": len(corpus_lines),
        "unique_queries": len({q for row in examples for q in row["queries"]}),
        "seed": seed,
    }
    (out_dir / "stats.json").write_text(
        json.dumps(stats, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    return stats


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate synthetic Scout planner data")
    parser.add_argument("--out", type=Path, default=Path("data/scout"))
    parser.add_argument("--count", type=int, default=8000)
    parser.add_argument("--seed", type=int, default=42)
    args = parser.parse_args()

    stats = materialize(args.out, args.count, args.seed)
    print(json.dumps(stats, ensure_ascii=False, indent=2))
    print(f"written to {args.out.resolve()}")


if __name__ == "__main__":
    main()
