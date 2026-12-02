"""Export Pulsar chat sessions to a JSONL file for SFT / LoRA.

Only user -> assistant pairs are exported. System prompts are not stored in
the database, so the training script can add one explicitly.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sqlite3
import statistics
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TRAINING = ROOT / "training"


def _valid_meta(raw: str | None) -> bool:
    if not raw:
        return True
    try:
        meta = json.loads(raw)
    except json.JSONDecodeError:
        return True
    return not meta.get("error")


def export_pairs(
    db_path: Path,
    out_path: Path,
    min_user: int,
    min_assistant: int,
    limit: int,
    system: str | None,
) -> dict:
    connection = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    connection.row_factory = sqlite3.Row
    rows = connection.execute(
        """
        SELECT m.session_id, s.mode, m.role, m.content, m.created_at, m.meta
        FROM messages m
        JOIN sessions s ON s.id = m.session_id
        ORDER BY m.session_id, m.created_at
        """
    ).fetchall()
    connection.close()

    sessions: dict[str, dict] = {}
    for row in rows:
        entry = sessions.setdefault(
            row["session_id"], {"mode": row["mode"], "messages": []}
        )
        entry["messages"].append(row)

    pairs: list[dict] = []
    seen: set[str] = set()
    skipped = 0
    for session_id, session in sessions.items():
        pending_user: str | None = None
        for message in session["messages"]:
            role = message["role"]
            content = (message["content"] or "").strip()
            if role == "user":
                pending_user = content
                continue
            if role != "assistant" or pending_user is None:
                continue

            assistant = content
            user = pending_user
            pending_user = None

            if len(user) < min_user or len(assistant) < min_assistant:
                skipped += 1
                continue
            if not _valid_meta(message["meta"]):
                skipped += 1
                continue

            fingerprint = hashlib.sha256((user + "\x00" + assistant).encode("utf-8")).hexdigest()
            if fingerprint in seen:
                skipped += 1
                continue
            seen.add(fingerprint)

            messages = []
            if system:
                messages.append({"role": "system", "content": system})
            messages.extend(
                [
                    {"role": "user", "content": user},
                    {"role": "assistant", "content": assistant},
                ]
            )
            pairs.append(
                {
                    "messages": messages,
                    "meta": {"session_id": session_id, "mode": session.get("mode")},
                }
            )
            if limit and len(pairs) >= limit:
                break
        if limit and len(pairs) >= limit:
            break

    out_path.parent.mkdir(parents=True, exist_ok=True)
    with out_path.open("w", encoding="utf-8", newline="\n") as handle:
        for pair in pairs:
            handle.write(json.dumps(pair, ensure_ascii=False) + "\n")

    assistant_lengths = [
        len(pair["messages"][-1]["content"]) for pair in pairs
    ]
    stats = {
        "db": str(db_path),
        "out": str(out_path),
        "sessions": len(sessions),
        "pairs": len(pairs),
        "skipped": skipped,
        "assistant_chars_median": int(statistics.median(assistant_lengths)) if assistant_lengths else 0,
        "assistant_chars_max": max(assistant_lengths) if assistant_lengths else 0,
    }
    (out_path.parent / "stats.json").write_text(
        json.dumps(stats, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    return stats


def main() -> None:
    parser = argparse.ArgumentParser(description="Export Pulsar sessions for LoRA")
    parser.add_argument("--db", type=Path, default=ROOT / "data" / "pulsar.db")
    parser.add_argument("--out", type=Path, default=TRAINING / "data" / "lora" / "pulsar-chats.jsonl")
    parser.add_argument("--min-user", type=int, default=8)
    parser.add_argument("--min-assistant", type=int, default=80)
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument("--system-file", type=Path, default=None)
    args = parser.parse_args()

    if not args.db.is_file():
        raise SystemExit(f"database not found: {args.db}")
    system = None
    if args.system_file:
        system = args.system_file.read_text(encoding="utf-8").strip()

    stats = export_pairs(
        args.db.resolve(),
        args.out.resolve(),
        args.min_user,
        args.min_assistant,
        args.limit,
        system,
    )
    print(json.dumps(stats, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
