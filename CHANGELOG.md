# Changelog

All notable changes to Pulsar are documented here.

## [0.2.1] - 2026-12-02

### Security

- Restrict `llama-server` CORS to localhost origins so arbitrary websites cannot call the local inference API.
- Update `cookie` to 0.18.3 (GHSA-8wcq-xq25-7fhm, CVE-2026-140014).

## [0.2.0] - 2026-12-02

### Added

- Automatic GPU layer selection based on available VRAM.
- Context reuse cache, parallel source reading, and `requestAnimationFrame` text rendering.
- Four themes: Pulsar, Graphite, Taiga, and Paper.
- Bundled Inter and Literata fonts with Cyrillic support and text size settings.
- Answer path metrics: time to first token, prompt size, generation speed.
- Speed test in settings.
- Unsloth Qwen3-4B-Instruct-2507 Q4_K_M model fetch script with SHA256 verification.
- Portable release packaging, checksums, and engine source snapshot.

### Changed

- Shorter prompt and improved source selection.
- Stronger citation and entity coverage checks.

### Known limitations

- Unsigned Windows executable.
- Portable-only distribution; no installer or auto-updater.
- Model weights are downloaded separately because of GitHub release asset limits.
