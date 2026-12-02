# Pulsar training workspace

Здесь живут два независимых трека обучения. Приложение Pulsar работает без них:
это исследовательская инфраструктура, а не runtime-зависимость.

```
training\
  scout\        Pulsar-Scout: крошечный планировщик поисковых запросов с нуля
  lora\         QLoRA для Qwen3-4B под формат и стиль ответов Pulsar
  data\         сгенерированные датасеты и токенизаторы (не коммитить)
  runs\         чекпойнты и GGUF (не коммитить)
  .venv\        изолированное Python-окружение (не коммитить)
```

## Статус

- Каркас Scout готов: генератор данных, SentencePiece-токенизатор, обучение,
  оценка, конвертация в GGUF и smoke-запуск через `engine\llama-server.exe`.
  Базовая модель `runs\scout-spm` проходит тест JSON/3 запроса/сущности на 100%,
  но обучена на синтетических шаблонах и не готова к поставке.
- Каркас LoRA готов: экспорт реальных сессий из `data\pulsar.db`,
  QLoRA-скрипт и конвертация адаптера в GGUF.
- Промышленных весов пока нет. Smoke-модель нужна только для проверки
  всего цикла и не является готовым планировщиком.

## Железо

| Задача | Минимум | Эта машина (GTX 1650 4 ГБ, 16 ГБ RAM) |
| --- | --- | --- |
| Scout, 3-5M параметров | CPU, 8 ГБ RAM | обучается локально за минуты |
| Scout, 15-30M параметров | GPU 6 ГБ+ | медленно на CPU, долго на 4 ГБ VRAM |
| QLoRA Qwen3-4B | GPU 8 ГБ+ | не помещается; нужен CPU-offload или аренда GPU |

QLoRA на 4 ГБ технически возможна с выгрузкой части слоёв в RAM, но один
прогон займёт дни. Для реального адаптера разумнее арендовать одну GPU
(A10/L4/4090) на 1-3 часа. Само приложение при этом остаётся полностью
локальным: обучение не требует облака, облако — лишь ускоритель.

## Scout

Контракт: на вход вопрос, на выход JSON-массив из трёх дополнительных
поисковых запросов. Исходный вопрос добавляет конвейер. Runtime уже умеет
запускать Scout вторым `llama-server` на порту `8100`, если файл лежит в
`llm\scout\pulsar-scout.gguf`; при ошибке или отсутствии файла остаются
Qwen3-4B и эвристический fallback.

```powershell
cd training
.\.venv\Scripts\python.exe -m scout.train --smoke
.\.venv\Scripts\python.exe -m scout.evaluate --run runs\scout-smoke --limit 30
powershell -ExecutionPolicy Bypass -File scout\export_gguf.ps1 -ModelDir runs\scout-smoke
powershell -ExecutionPolicy Bypass -File scout\smoke_gguf.ps1 -Model runs\scout-smoke\scout-f16.gguf
```

Полный датасет и обычное обучение:

```powershell
.\.venv\Scripts\python.exe -m scout.dataset --out data\scout --count 8000
.\.venv\Scripts\python.exe -m scout.tokenizer --corpus data\scout\corpus.txt --out data\scout\tokenizer --vocab 4096
.\.venv\Scripts\python.exe -m scout.train --data data\scout --out runs\scout --epochs 6
.\.venv\Scripts\python.exe -m scout.evaluate --run runs\scout --limit 50
powershell -ExecutionPolicy Bypass -File scout\export_gguf.ps1 -ModelDir runs\scout
powershell -ExecutionPolicy Bypass -File scout\smoke_gguf.ps1 -Model runs\scout\scout-f16.gguf
Copy-Item runs\scout\scout-f16.gguf ..\llm\scout\pulsar-scout.gguf
```

Метрики приёмки для Scout:

- JSON валиден в ≥ 99% случаев (в runtime дополнительно включается GBNF);
- ровно три непустых запроса, без дублей;
- задержка генерации < 300 мс на CPU;
- на отложенном наборе запросы не теряют ключевую сущность вопроса.

Baseline `runs\scout-spm` (3,4 млн параметров) даёт 1.0 по JSON, числу
запросов, уникальности и сущностям на 30 примерах теста. Но тест собран из
тех же шаблонов: на незнакомых вопросах модель путает сущности. Поэтому
baseline не входит в поставку. Синтетические шаблоны — стартовая площадка,
а не замена реальным данным. Следующий шаг — собрать 2-5 тыс. реальных
вопросов и планов, проверить их вручную и только потом масштабировать
обучение.

## LoRA

Экспорт истории в JSONL (данные не покидают машину):

```powershell
cd training
.\.venv\Scripts\python.exe lora\export_sessions.py --db ..\data\pulsar.db --out data\lora\pulsar-chats.jsonl
.\.venv\Scripts\python.exe lora\train_qlora.py --dry-run --data data\lora\pulsar-chats.jsonl
```

Реальное обучение требует отдельного окружения с `peft`, `bitsandbytes`,
`accelerate` и `datasets` (см. `lora\requirements.txt`):

```powershell
.\.venv\Scripts\python.exe -m pip install -r lora\requirements.txt
.\.venv\Scripts\python.exe lora\train_qlora.py --model Qwen\Qwen3-4B-Instruct-2507 --data data\lora\pulsar-chats.jsonl --out runs\lora-qwen3-4b
```

Адаптер в GGUF для llama.cpp:

```powershell
.\.venv\Scripts\python.exe ..\engine-src\llama.cpp-master\convert_lora_to_gguf.py runs\lora-qwen3-4b --base-model-id Qwen/Qwen3-4B-Instruct-2507 --outfile runs\lora-qwen3-4b\pulsar-lora.gguf
```

Для конвертации нужен исходник llama.cpp. В git-репозитории его нет:
возьмите `llama.cpp-0.9.0-dev-source.tar.gz` из Releases и распакуйте в
`engine-src\llama.cpp-master`.

Затем `llm\loras\pulsar-lora.gguf` подхватывается движком (интеграция
описана в `lora\README.md`).

## Лицензии и приватность

- Qwen3-4B-Instruct-2507 — Apache 2.0; адаптер наследует лицензию базовой модели.
- Scout обучается с нуля; его данные и веса принадлежат проекту Pulsar.
- История сессий может содержать личные данные. Экспорт и обучение выполняются
  только локально и только по явной команде пользователя.
