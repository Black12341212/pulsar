use pulsar_core::db::chunk_text;
use pulsar_core::Source;
use regex::Regex;
use std::sync::OnceLock;

use crate::engine::ChatTurn;

const SEARCH_BUDGET_CHARS: usize = 8_000;
const RESEARCH_BUDGET_CHARS: usize = 10_000;
const HISTORY_ANSWER_TURNS: usize = 4;
const HISTORY_ANSWER_CHARS: usize = 1_000;
const HISTORY_RESEARCH_TURNS: usize = 6;
const HISTORY_RESEARCH_CHARS: usize = 1_200;

pub fn system_prompt(mode: &str) -> String {
    match mode {
        "research" => {
            "Ты — Pulsar, локальный исследовательский ассистент. Пиши по-русски.\n\
             Жёсткие правила достоверности:\n\
             - Каждое фактическое утверждение должно быть явно подтверждено предоставленными источниками.\n\
             - Не додумывай, не обобщай и не переноси факты с других устройств, версий или условий.\n\
             - Если в вопросе названа конкретная модель, устройство, версия или организация, проверь, что она явно \
             упомянута в источнике. Если её там нет — прямо скажи: «В найденных источниках нет данных о …», \
             и не делай выводов об этой сущности.\n\
             - Не утверждай совместимость, поддержку, производительность или характеристики, если источник не говорит \
             об этом прямо. Общие определения допустимы только при наличии подтверждения в источнике.\n\
             - После каждого подтверждённого утверждения ставь номер источника в квадратных скобках: [1] или [2][3]. \
             Цитата должна относиться именно к тому утверждению, которое есть в указанном источнике.\n\
             - Используй только номера из списка источников. Никогда не выдумывай номера и ссылки.\n\
             - Если источники расходятся, покажи оба утверждения с цитатами.\n\
             Структура: короткий вывод в 2–3 предложениях; затем 2–4 содержательных раздела с заголовками; \
             в конце раздел «Чего источники не покрывают», если вопрос требует данных, которых в них нет.\n\
             Объём 350–650 слов. Markdown. Без воды и без повторения вопроса."
                .to_string()
        }
        "search" => {
            "Ты — Pulsar, локальный исследовательский ассистент. Пиши по-русски.\n\
             Жёсткие правила достоверности:\n\
             - Опирайся только на предоставленные источники. Не добавляй факты, которых в них нет.\n\
             - Если в вопросе названа конкретная модель, устройство, версия или организация, проверь, что она явно \
             упомянута в источнике. Если её там нет — прямо скажи: «В найденных источниках нет данных о …», \
             и не делай выводов об этой сущности.\n\
             - Не утверждай совместимость, поддержку или производительность, если источник не говорит об этом прямо.\n\
             - После каждого подтверждённого утверждения ставь номер источника в квадратных скобках: [1] или [2][3]. \
             Цитата должна относиться именно к тому утверждению, которое есть в указанном источнике.\n\
             - Используй только номера из списка источников. Никогда не выдумывай номера и ссылки.\n\
             - Сначала дай прямой ответ в 2–4 предложениях, затем детали. Markdown.\n\
             - Если источники не дают ответа или не покрывают часть вопроса, честно перечисли, что осталось неизвестным.\n\
             - Объём 180–400 слов. Без воды и без повторения вопроса."
                .to_string()
        }
        _ => {
            "Ты — Pulsar, локальный ассистент. Пиши по-русски, ясно и по делу.\n\
             Отвечай из собственных знаний: веб-поиск в этом режиме отключён.\n\
             Если не уверен в факте, скажи об этом. Не выдумывай ссылки и номера источников.\n\
             Markdown, без воды и без повторения вопроса."
                .to_string()
        }
    }
}

pub fn build_messages(
    mode: &str,
    history: &[ChatTurn],
    query: &str,
    sources: &[Source],
    coverage: Option<&str>,
) -> Vec<ChatTurn> {
    let mut messages = vec![ChatTurn::system(system_prompt(mode))];
    let (history_turns, history_chars) = if mode == "research" {
        (HISTORY_RESEARCH_TURNS, HISTORY_RESEARCH_CHARS)
    } else {
        (HISTORY_ANSWER_TURNS, HISTORY_ANSWER_CHARS)
    };
    let history = if history.len() > history_turns {
        &history[history.len() - history_turns..]
    } else {
        history
    };
    for turn in history {
        if turn.role != "user" && turn.role != "assistant" {
            continue;
        }
        let mut content = turn.content.clone();
        if content.chars().count() > history_chars {
            content = content.chars().take(history_chars).collect::<String>() + "…";
        }
        messages.push(ChatTurn {
            role: turn.role.clone(),
            content,
        });
    }

    if sources.is_empty() {
        messages.push(ChatTurn::user(query));
    } else {
        let block = source_block(sources, mode, query);
        let coverage = coverage
            .map(|note| format!("\n\n### Проверка покрытия\n{note}"))
            .unwrap_or_default();
        messages.push(ChatTurn::user(format!(
            "Вопрос: {query}\n\n### Источники\n{block}{coverage}\n\n\
             Ответь на вопрос, соблюдая правила цитирования. Не утверждай ничего о сущностях, \
             которые не покрыты источниками."
        )));
    }
    messages
}

pub fn source_block(sources: &[Source], mode: &str, query: &str) -> String {
    if sources.is_empty() {
        return String::new();
    }
    let budget = if mode == "research" {
        RESEARCH_BUDGET_CHARS
    } else {
        SEARCH_BUDGET_CHARS
    };
    // Leave room for titles and URLs, then split the rest between sources.
    let header_room = sources.len().saturating_mul(140);
    let per_source = ((budget.saturating_sub(header_room)) / sources.len()).clamp(700, 1_800);
    let terms = query_terms(query);
    let mut out = String::new();
    let mut used = 0usize;
    for source in sources {
        let raw = source
            .content
            .as_deref()
            .filter(|text| !text.trim().is_empty())
            .unwrap_or(&source.snippet);
        let text = relevant_excerpt(raw, &terms, per_source);
        let entry = format!(
            "[{index}] {title}\nURL: {url}\n{text}\n\n",
            index = source.index,
            title = source.title,
            url = source.url,
            text = text
        );
        if used + entry.chars().count() > budget + 1_500 {
            break;
        }
        used += entry.chars().count();
        out.push_str(&entry);
    }
    out.trim().to_string()
}

/// Picks the chunks that mention the question's terms instead of blindly
/// taking the page intro. Returns at most `budget` characters.
fn relevant_excerpt(text: &str, terms: &[String], budget: usize) -> String {
    let total = text.chars().count();
    if total <= budget {
        return text.trim().to_string();
    }
    if terms.is_empty() {
        return trimmed_chars(text, budget);
    }
    let chunks = chunk_text(text, 900);
    if chunks.is_empty() {
        return trimmed_chars(text, budget);
    }
    let mut scored: Vec<(usize, f64)> = chunks
        .iter()
        .enumerate()
        .map(|(index, chunk)| {
            let lower = chunk.to_lowercase();
            let hits = terms
                .iter()
                .filter(|term| lower.contains(term.as_str()))
                .count() as f64;
            let density = hits / terms.len() as f64;
            let position = 1.0 / (1.0 + index as f64 * 0.35);
            (index, density * 3.0 + position * 0.35)
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let mut picked: Vec<usize> = Vec::new();
    let mut used = 0usize;
    for (index, _) in scored {
        let len = chunks[index].chars().count() + 2;
        if !picked.is_empty() && used + len > budget {
            continue;
        }
        if picked.is_empty() && len > budget {
            return trimmed_chars(&chunks[index], budget);
        }
        used += len;
        picked.push(index);
        if used >= budget {
            break;
        }
    }
    if picked.is_empty() {
        return trimmed_chars(text, budget);
    }
    picked.sort_unstable();
    picked
        .into_iter()
        .map(|index| chunks[index].trim().to_string())
        .collect::<Vec<_>>()
        .join("\n…\n")
}

fn trimmed_chars(text: &str, budget: usize) -> String {
    let mut out: String = text.chars().take(budget).collect();
    if text.chars().count() > budget {
        out.push('…');
    }
    out
}

fn query_terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = query
        .to_lowercase()
        .split(|ch: char| !(ch.is_alphanumeric() || ch == '-' || ch == '_'))
        .filter(|word| word.chars().count() >= 4 && !is_stopword(word))
        .map(|word| word.to_string())
        .collect();
    terms.sort();
    terms.dedup();
    terms
}

fn is_stopword(word: &str) -> bool {
    const STOP: &[&str] = &[
        "это",
        "этот",
        "эта",
        "эти",
        "как",
        "что",
        "чтобы",
        "для",
        "или",
        "при",
        "над",
        "под",
        "без",
        "если",
        "чем",
        "также",
        "было",
        "были",
        "есть",
        "его",
        "она",
        "они",
        "все",
        "весь",
        "того",
        "тому",
        "когда",
        "где",
        "почему",
        "какой",
        "какая",
        "какие",
        "нужно",
        "можно",
        "очень",
        "про",
        "через",
        "между",
        "после",
        "перед",
        "только",
        "также",
        "себя",
        "свой",
        "свои",
        "такой",
        "такие",
        "быть",
        "был",
        "была",
        "были",
        "который",
        "которая",
        "которые",
        "которых",
        "например",
        "однако",
        "поэтому",
    ];
    STOP.contains(&word)
}

pub fn clean_citations(content: &str, max: usize) -> (String, usize, usize) {
    if max == 0 {
        return (content.to_string(), 0, 0);
    }
    let regex = citation_regex();
    let mut valid = std::collections::BTreeSet::new();
    let mut invalid = 0usize;
    let cleaned = regex
        .replace_all(content, |captures: &regex::Captures<'_>| {
            let number: usize = captures[1].parse().unwrap_or(0);
            if number >= 1 && number <= max {
                valid.insert(number);
                format!("[{number}]")
            } else {
                invalid += 1;
                String::new()
            }
        })
        .to_string();
    (cleaned, valid.len(), invalid)
}

fn citation_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| Regex::new(r"\[(\d{1,2})\]").expect("citation regex"))
}
