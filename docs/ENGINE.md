# Engine build

Pulsar uses a prebuilt `llama-server.exe` and its DLLs from llama.cpp with the Vulkan backend and CPU fallback.

## Version used by Pulsar 0.2.0

- llama.cpp: `0.9.0-dev` (the binary reports `commit unknown`, so the exact source snapshot is identified by the archive hash below)
- Source archive: `engine-src/llama.cpp.tar.gz`
- SHA256: `d77e975d7ce69bdc8b6c04a564c7ef82e534d1085a7fa38c22bd7265d0c449fd`
- SPIRV-Headers source archive: `engine-src/spirv-headers.tar.gz`
- SHA256: `2b6eb0f84fda4fd099e356e2a52b9c46521bf9d8dcb492873ebbfb010fe6a2b`
- Build toolchain: MSVC 19.44, Vulkan SDK 1.4.304.1, CMake + Ninja.

The exact llama.cpp source snapshot is attached to the GitHub release as `llama.cpp-0.9.0-dev-source.tar.gz`; `SPIRV-Headers-source.tar.gz` is attached as well. For the next release, pin the upstream commit or tag explicitly so the binary and source are unambiguously matched.

## Build

Extract `llama.cpp-0.9.0-dev-source.tar.gz` into `engine-src\llama.cpp-master`, then:

```powershell
cmake -S engine-src\llama.cpp-master -B engine-src\llama.cpp-master\build-vulkan -G Ninja `
  -DCMAKE_BUILD_TYPE=Release -DGGML_VULKAN=ON
cmake --build engine-src\llama.cpp-master\build-vulkan --target llama-server
```

Copy `llama-server.exe`, `ggml*.dll`, `llama*.dll`, and `mtmd.dll` into `engine\`.

The release package contains the prebuilt engine binaries and the license texts in `licenses/llama.cpp-LICENSE.txt` and `licenses/SPIRV-Headers-LICENSE.txt`.

## CPU fallback

The Vulkan build includes the CPU backend. If no Vulkan device is available, llama.cpp should fall back to CPU; verify this on a machine without a Vulkan-capable GPU before publishing a release. If the fallback does not work, build a CPU-only engine and select it at runtime or ship it as a separate fallback.
