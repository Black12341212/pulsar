# Contributing

Thanks for considering a contribution to Pulsar.

## Before you start

- Read `README.md` and `docs/ENGINE.md`.
- For a significant change, open an issue first to discuss the approach.
- By contributing, you agree that your contribution is licensed under the project's MIT license.

## Development

```powershell
pnpm install --frozen-lockfile
pnpm build
pnpm tauri dev
```

Rust toolchain, Node, pnpm, and engine requirements are described in `README.md`. The engine source and model weights are not stored in git.

## Checks

```powershell
pnpm build
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets
```

## What not to commit

- `data/`, `llm/models/`, `engine/`, `engine-src/`, `release/`, `target/`, `node_modules/`.
- Model weights, GGUF files, databases, logs, exported chats, or training runs.
- Secrets, tokens, personal paths, or personal data.

The repository has a pre-commit hook in `.githooks/pre-commit`; enable it with:

```powershell
git config core.hooksPath .githooks
```

## Pull requests

- Keep changes focused and explain the motivation.
- Include tests where practical.
- Update documentation and `CHANGELOG.md` for user-visible changes.
- Do not include generated binaries or model files.
