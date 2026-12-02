# Third-party notices

Pulsar использует и распространяет следующие компоненты. Лицензии приведены для удобства; юридически значимые тексты — по ссылкам и в каталогах исходников.

## Модель

**Qwen3-4B-Instruct-2507** (GGUF Q4_K_M)
- Правообладатель: Alibaba Cloud / Qwen Team
- Лицензия: Apache License 2.0
- Карточка модели: https://huggingface.co/Qwen/Qwen3-4B-Instruct-2507
- Лицензия: https://www.apache.org/licenses/LICENSE-2.0
- Квантование Q4_K_M: Unsloth
- Репозиторий квантования: https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF
- Файл: `Qwen3-4B-Instruct-2507-Q4_K_M.gguf`
- Размер: 2 497 281 120 байт (2,33 ГиБ)
- SHA256: `3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`

Модель не входит в slim-релиз и скачивается скриптом `scripts/fetch-model.ps1`. Веса распространяются по Apache 2.0; при перераспространении сохраняйте уведомление об авторских правах и текст лицензии.

## Движок

**llama.cpp** (`llama-server.exe` и DLL)
- Правообладатель: ggml-org и участники проекта
- Лицензия: MIT
- Репозиторий: https://github.com/ggml-org/llama.cpp
- Версия в сборке 0.2.1: `0.9.0-dev`
- Исходный снапшот: `llama.cpp-0.9.0-dev-source.tar.gz` в релизе; SHA256 `d77e975d7ce69bdc8b6c04a564c7ef82e534d1085a7fa38c22bd7265d0c449fd`
- Текст лицензии: `licenses/llama.cpp-LICENSE.txt`

**SPIRV-Headers** (заголовки для Vulkan-бэкенда)
- Лицензия: MIT / Apache 2.0 (см. файл проекта)
- Репозиторий: https://github.com/KhronosGroup/SPIRV-Headers
- Исходный снапшот: `SPIRV-Headers-source.tar.gz` в релизе; SHA256 `2b6eb0f84fda4fd099e356e2a52b9c46521bf9d8dcb492873ebbfb010fe6a2b`
- Текст лицензии: `licenses/SPIRV-Headers-LICENSE.txt`

## Шрифты

**Inter** (UI, вариативный 400–700, кириллица и латиница)
- Правообладатель: The Inter Project Authors
- Лицензия: SIL Open Font License 1.1
- https://github.com/rsms/inter
- Текст лицензии: `licenses/OFL-Inter.txt`
- В приложении: `public/fonts/inter-*.woff2` (подмножества, собранные Google Fonts)

**Literata** (текст ответов, вариативный 400–700, обычный и курсив)
- Правообладатель: The Literata Project Authors
- Лицензия: SIL Open Font License 1.1
- https://github.com/googlefonts/literata
- Текст лицензии: `licenses/OFL-Literata.txt`
- В приложении: `public/fonts/literata-*.woff2` (подмножества, собранные Google Fonts)

Шрифты включены в поставку и работают офлайн: приложение не обращается к Google Fonts и другим CDN.

## Приложение

**Tauri** и плагины Tauri
- Лицензия: MIT / Apache 2.0
- https://github.com/tauri-apps/tauri

**React**, **React DOM**
- Лицензия: MIT
- https://github.com/facebook/react

**Zustand**
- Лицензия: MIT
- https://github.com/pmndrs/zustand

**react-markdown**, **remark-gfm**
- Лицензия: MIT
- https://github.com/remarkjs/react-markdown
- https://github.com/remarkjs/remark-gfm

**lucide-react**
- Лицензия: ISC
- https://github.com/lucide-icons/lucide

**SQLite** (через `rusqlite`, bundled)
- Public Domain
- https://www.sqlite.org/copyright.html

**Reqwest**, **scraper**, **serde**, **tokio**, **regex**, **url**, **uuid**, **chrono**, **anyhow**, **thiserror**
- Лицензии MIT / Apache 2.0 (в зависимости от крейта)
- https://github.com/seanmonstar/reqwest
- https://github.com/rust-scraper/scraper
- https://github.com/serde-rs/serde
- https://github.com/tokio-rs/tokio

**WebView2 Runtime**
- Распространяется Microsoft; используется системная установка, runtime не входит в portable-пакет.
- https://developer.microsoft.com/microsoft-edge/webview2/

## Поисковые источники

Pulsar обращается к публичным HTML/RSS-эндпоинтам DuckDuckGo, Bing, Wikipedia и Bing News. Проект не аффилирован с этими сервисами. При использовании соблюдайте условия соответствующих сайтов; приложение не обходит платные ограничения и не хранит учётные данные.
