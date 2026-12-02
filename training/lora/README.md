# LoRA for Qwen3-4B

Адаптер учит базовую модель стилю Pulsar: короткий ответ, русский язык,
ссылки `[n]`, честное «в источниках нет данных». База и адаптер остаются
локальными; обучение можно провести на одной арендованной GPU.

## Данные

`export_sessions.py` читает `data\pulsar.db` и превращает пары
«пользователь → ассистент» в JSONL:

```json
{"messages":[{"role":"user","content":"..."},{"role":"assistant","content":"..."}],
 "meta":{"session_id":"...","mode":"search"}}
```

```powershell
cd training
.\.venv\Scripts\python.exe lora\export_sessions.py --db ..\data\pulsar.db --out data\lora\pulsar-chats.jsonl
```

Экспорт пропускает сообщения с ошибками, короткие ответы и дубли.
История может содержать личные данные: проверьте файл перед обучением
и не публикуйте его.

## Обучение

Нужны `peft`, `bitsandbytes`, `accelerate`, `datasets`:

```powershell
.\.venv\Scripts\python.exe -m pip install -r lora\requirements.txt
.\.venv\Scripts\python.exe lora\train_qlora.py `
  --model Qwen\Qwen3-4B-Instruct-2507 `
  --data data\lora\pulsar-chats.jsonl `
  --out runs\lora-qwen3-4b `
  --max-seq-len 2048 `
  --epochs 1
```

`--dry-run` проверяет формат и статистику без загрузки модели:

```powershell
.\.venv\Scripts\python.exe lora\train_qlora.py --dry-run --data data\lora\pulsar-chats.jsonl
```

### Железо

QLoRA Qwen3-4B в 4 бита требует примерно 6-8 ГБ VRAM на батч 1
с gradient checkpointing. На GTX 1650 4 ГБ возможен `--max-gpu-gb 3.5`
с выгрузкой части слоёв в RAM, но обучение будет очень медленным.
Практичный вариант — одна GPU 16-24 ГБ на 1-3 часа.

### Формат и маска

Скрипт применяет chat template Qwen3 и маскирует системную часть и вопрос:
loss считается только по ответу ассистента. Ответы с цитатами `[n]`
учатся как есть, чтобы модель запомнила формат ссылок.

## Конвертация в GGUF

llama.cpp умеет применять LoRA без слияния с базой:

```powershell
.\.venv\Scripts\python.exe ..\engine-src\llama.cpp-master\convert_lora_to_gguf.py `
  runs\lora-qwen3-4b `
  --base-model-id Qwen/Qwen3-4B-Instruct-2507 `
  --outfile runs\lora-qwen3-4b\pulsar-lora.gguf
```

Исходник llama.cpp не входит в git; возьмите его из релизного архива
`llama.cpp-0.9.0-dev-source.tar.gz` и распакуйте в `engine-src\llama.cpp-master`.

Положите файл в `llm\loras\pulsar-lora.gguf`: движок подхватит его
автоматически через `--lora` при следующем запуске. Проверить адаптер
вручную можно так:

```powershell
engine\llama-server.exe -m llm\models\qwen3-4b-instruct-2507-q4_k_m.gguf `
  --lora llm\loras\pulsar-lora.gguf --host 127.0.0.1 --port 8099 -c 8192 -ngl 24
```

## Приёмка

- адаптер не ухудшает следование источникам и не добавляет выдуманные `[n]`;
- ответы остаются в пределах 180-650 слов в зависимости от режима;
- на 50 контрольных вопросах с источниками цитаты валидны в ≥ 95% ответов;
- сравнение с базой без адаптера слепое, по фиксированному набору вопросов.
