# Pulsar

Pulsar is a local research station for Windows: a private LLM engine, web search, page reading, citations, and an offline library. No accounts, no cloud AI APIs, no telemetry.

**Status:** 0.2.0 · Windows 10/11 x64 · Russian UI

[![CI](https://github.com/Black12341212/pulsar/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Black12341212/pulsar/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

## Download

1. Download `Pulsar-0.2.0-win64-portable.zip` from [Releases](https://github.com/Black12341212/pulsar/releases/latest).
2. Extract it anywhere.
3. Download the model (~2.4 GB) and verify its SHA256:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\fetch-model.ps1
```

The model is not bundled in the release because GitHub limits each release asset to 2 GiB, while the Q4_K_M weights are 2.33 GiB. The script downloads `Qwen3-4B-Instruct-2507-Q4_K_M.gguf` from Unsloth and verifies its hash.

4. Run `Pulsar.exe`.

The executable is unsigned, so Windows SmartScreen may warn. Download only from this repository's Releases and verify `SHA256SUMS.txt`.

## Features

- Local Qwen3-4B-Instruct-2507 inference through llama.cpp with Vulkan and CPU fallback.
- Web search with multiple adapters, page extraction, citations `[n]`, and a SQLite FTS5 library.
- Research mode, source panel, offline history, four themes, local fonts.
- All mutable data stays in the `data\` directory next to `Pulsar.exe`.

## Requirements

- Windows 10/11 x64 and WebView2 Runtime.
- Vulkan-capable GPU recommended; CPU fallback is available.
- 8 GB RAM minimum, 16 GB recommended.
- About 4 GB of disk space with the model.

## Build from source

Rust 1.99.1 (see `rust-toolchain.toml`), Node.js 22+, pnpm 12+, CMake/Ninja, Visual Studio Build Tools, and the Vulkan SDK for the engine.

```powershell
pnpm install --frozen-lockfile
pnpm build
pnpm tauri build
```

The engine is built separately from the llama.cpp source snapshot; see [docs/ENGINE.md](docs/ENGINE.md). Package the portable build with:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package-portable.ps1 -SkipModel
```

## Licenses

- Pulsar source code: MIT.
- Qwen3-4B-Instruct-2507: Apache 2.0; Q4_K_M quantization by Unsloth.
- llama.cpp: MIT; SPIRV-Headers: MIT/Apache 2.0.
- Inter and Literata fonts: SIL OFL 1.1.

See [THIRD-PARTY.md](THIRD-PARTY.md) for details, attribution, and the model hash.

Pulsar is an independent project and is not affiliated with Apache Pulsar.
