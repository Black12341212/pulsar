use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use futures_util::stream::{self, StreamExt};
use pulsar_core::{now_ms, Database, MessageMeta, PageRecord, PipelineEvent, Settings, Source};
use pulsar_search::{cache_key, SearchEngine};
use regex::Regex;
use std::sync::OnceLock;

use crate::engine::{ChatTurn, EngineClient, GenParams};
use crate::prompt::{build_messages, clean_citations};

pub trait ChatSink: Send + Sync {
    fn pipeline(&self, event: &PipelineEvent);
    fn sources(&self, sources: &[Source]);
    fn token(&self, delta: &str);
}

pub struct ChatJob {
    pub text: String,
    pub mode: String,
    pub settings: Settings,
    pub port: u16,
    pub scout_port: Option<u16>,
    pub model: String,
    pub history: Vec<ChatTurn>,
    pub cancel: Arc<AtomicBool>,
}

pub struct PipelineResult {
    pub content: String,
    pub meta: MessageMeta,
    pub cancelled: bool,
    pub error: Option<String>,
}

struct Emitter<'a> {
    sink: &'a dyn ChatSink,
    events: Vec<PipelineEvent>,
}

impl<'a> Emitter<'a> {
    fn new(sink: &'a dyn ChatSink) -> Self {
        Self {
            sink,
            events: Vec::new(),
        }
    }

    fn stage(&mut self, stage: &str, label: &str, detail: Option<String>) {
        let event = PipelineEvent {
            stage: stage.to_string(),
            label: label.to_string(),
            detail,
            at: now_ms(),
        };
        self.sink.pipeline(&event);
        self.events.push(event);
    }
}

pub async fn run(job: ChatJob, db_path: PathBuf, sink: &dyn ChatSink) -> Result<PipelineResult> {
    let db = Database::open(&db_path)?;
    let started = Instant::now();
    let mut emitter = Emitter::new(sink);
    let engine = EngineClient::new(job.port);
    let mut sources: Vec<Source> = Vec::new();

    let use_web = job.mode != "answer" && job.settings.search_enabled;
    let mut read_count = 0usize;
    let mut planned_queries: Vec<String> = Vec::new();

    if use_web {
        let search_engine = SearchEngine::new()?;
        let (queries, planner) = if job.mode == "research" {
            let plan = plan_queries(&engine, &job.text, job.scout_port).await;
            (plan.queries, plan.planner)
        } else {
            (vec![job.text.trim().to_string()], "запрос")
        };
        planned_queries = queries.clone();
        emitter.stage(
            "plan",
            "План запроса",
            Some(if queries.len() > 1 {
                format!("{} поисковых запроса · {planner}", queries.len())
            } else {
                "1 поисковый запрос".to_string()
            }),
        );

        let target = if job.mode == "research" {
            job.settings.research_sources.clamp(4, 24) as usize
        } else {
            job.settings.source_count.clamp(3, 20) as usize
        };
        let candidate_limit = (target * 3).clamp(12, 48);
        let key = cache_key(&queries, candidate_limit);

        let cached = db.cache_get(&key, 20 * 60 * 1000).ok().flatten();
        let cached_response = cached
            .as_deref()
            .and_then(|raw| serde_json::from_str::<pulsar_core::SearchResponse>(raw).ok());
        let response = if let Some(response) = cached_response {
            emitter.stage(
                "search",
                "Поиск в открытом вебе",
                Some("из локального кэша".to_string()),
            );
            response
        } else {
            let response = search_engine.search(&queries, candidate_limit).await;
            if let Ok(raw) = serde_json::to_string(&response) {
                let _ = db.cache_put(&key, &raw);
            }
            let adapter_errors = response
                .adapters
                .iter()
                .filter_map(|adapter| {
                    adapter
                        .error
                        .as_ref()
                        .map(|error| (adapter.name.clone(), error.clone()))
                })
                .collect::<Vec<_>>();
            let detail = if adapter_errors.is_empty() {
                format!(
                    "{} результатов, {} адаптера",
                    response.sources.len(),
                    response.adapters.len()
                )
            } else {
                format!(
                    "{} результатов; {}",
                    response.sources.len(),
                    adapter_errors
                        .iter()
                        .map(|(name, _)| name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                        + " ответили с ограничением"
                )
            };
            emitter.stage("search", "Поиск в открытом вебе", Some(detail));
            response
        };

        sources = select_sources(response.sources, target, &job.mode);
        if sources.is_empty() {
            emitter.stage(
                "search",
                "Источники не найдены",
                Some("адаптеры не дали пригодных ссылок".to_string()),
            );
        } else {
            sink.sources(&sources);
            let total_sources = sources.len();
            emitter.stage(
                "read",
                "Читаю источники",
                Some(format!("0 из {total_sources}")),
            );

            let fetches = stream::iter(sources.into_iter().map(|source| {
                let engine = search_engine.clone();
                let cancel = job.cancel.clone();
                async move {
                    if cancel.load(Ordering::Relaxed) {
                        return (source, None);
                    }
                    let result = engine.fetch(&source.url).await;
                    (source, Some(result))
                }
            }))
            .buffer_unordered(6);
            futures_util::pin_mut!(fetches);

            let mut updated: Vec<Source> = Vec::new();
            while let Some((mut source, result)) = fetches.next().await {
                if job.cancel.load(Ordering::Relaxed) {
                    break;
                }
                match result {
                    Some(Ok(page)) => {
                        let chunks = pulsar_core::db::chunk_text(&page.text, 1200);
                        let record = PageRecord {
                            id: source.id.clone(),
                            url: page.url.clone(),
                            title: page.title.clone(),
                            domain: page.domain.clone(),
                            text: page.text.clone(),
                            snippet: page.snippet.clone(),
                            chunks,
                        };
                        if db.upsert_page(&record).is_ok() {
                            read_count += 1;
                        }
                        source.title = page.title;
                        source.snippet = page.snippet;
                        source.published = page.published.or(source.published);
                        source.content = Some(page.text);
                        source.fetched = Some(true);
                        source.domain = page.domain;
                    }
                    _ => {
                        source.fetched = Some(false);
                    }
                }
                updated.push(source);
                emitter.stage(
                    "read",
                    "Читаю источники",
                    Some(format!("{} из {total_sources}", updated.len())),
                );
            }
            sources = updated;
            emitter.stage(
                "read",
                "Источники прочитаны",
                Some(format!("{read_count} из {}", sources.len())),
            );
        }
    } else {
        emitter.stage("plan", "Локальный ответ", None);
    }

    let mut coverage: Option<String> = None;
    if !sources.is_empty() {
        sources = rank_sources(sources, &job.text);
        for (index, source) in sources.iter_mut().enumerate() {
            source.index = index + 1;
        }
        sink.sources(&sources);
        coverage = coverage_note(&job.text, &sources);
        emitter.stage(
            "rank",
            "Отбираю лучшее",
            Some(match coverage.as_deref() {
                Some(note) => format!("{} источников · {note}", sources.len()),
                None => format!("{} источников", sources.len()),
            }),
        );
    }

    let prompt_sources: Vec<Source> = sources
        .iter()
        .map(|source| {
            let mut source = source.clone();
            if source.content.is_none() && source.snippet.is_empty() {
                source.snippet = source.title.clone();
            }
            source
        })
        .collect();
    let messages = build_messages(
        &job.mode,
        &job.history,
        &job.text,
        &prompt_sources,
        coverage.as_deref(),
    );
    let params = GenParams {
        temperature: job.settings.temperature,
        top_p: job.settings.top_p,
        max_tokens: job.settings.max_tokens.clamp(256, 8192),
    };
    emitter.stage("write", "Пишу ответ", Some(job.model.clone()));

    let mut streamed = String::new();
    let stream_result = engine
        .stream(&messages, &params, &job.cancel, |delta| {
            streamed.push_str(delta);
            sink.token(delta);
        })
        .await;

    let mut meta = MessageMeta {
        mode: Some(job.mode.clone()),
        model: Some(job.model.clone()),
        ..Default::default()
    };
    let error: Option<String>;
    let mut cancelled = false;

    match stream_result {
        Ok(generation) => {
            let mut content = generation.content;
            if content.is_empty() {
                content = streamed;
            }
            if !sources.is_empty() {
                let (cleaned, valid, invalid) = clean_citations(&content, sources.len());
                if invalid > 0 {
                    content = cleaned;
                }
                emitter.stage(
                    "verify",
                    "Проверка цитат",
                    Some(if invalid > 0 {
                        format!("{valid} цитат, убрано {invalid} неверных")
                    } else {
                        format!("{valid} цитат")
                    }),
                );
            }
            cancelled = generation.cancelled;
            meta.tokens_per_second = generation.tokens_per_second;
            meta.time_to_first_token_ms = generation.time_to_first_token_ms;
            meta.prompt_tokens = generation.prompt_tokens;
            meta.prompt_tokens_per_second = generation.prompt_tokens_per_second;
            meta.completion_tokens = generation.completion_tokens;
            if cancelled {
                meta.error = Some("Остановлено пользователем".into());
            }
            meta.sources = meta_sources(&sources);
            meta.queries = planned_queries;
            meta.duration_ms = Some(started.elapsed().as_millis() as u64);
            meta.pipeline = emitter.events;
            return Ok(PipelineResult {
                content,
                meta,
                cancelled,
                error: None,
            });
        }
        Err(stream_error) => {
            error = Some(stream_error.to_string());
            meta.error = Some(stream_error.to_string());
        }
    }

    meta.sources = meta_sources(&sources);
    meta.queries = planned_queries;
    meta.duration_ms = Some(started.elapsed().as_millis() as u64);
    meta.pipeline = emitter.events;
    Ok(PipelineResult {
        content: streamed,
        meta,
        cancelled,
        error,
    })
}

struct Plan {
    queries: Vec<String>,
    planner: &'static str,
}

async fn plan_queries(engine: &EngineClient, query: &str, scout_port: Option<u16>) -> Plan {
    if let Some(port) = scout_port {
        if let Some(queries) = scout_plan(port, query).await {
            return Plan {
                queries,
                planner: "Scout",
            };
        }
    }
    plan_with_main(engine, query).await
}

async fn scout_plan(port: u16, query: &str) -> Option<Vec<String>> {
    let question: String = query.trim().chars().take(280).collect();
    let prompt = format!("### Задача\n{question}\n### План\n");
    let params = GenParams {
        temperature: 0.0,
        top_p: 1.0,
        max_tokens: 96,
    };
    let client = EngineClient::new(port);
    let result = tokio::time::timeout(
        Duration::from_secs(4),
        client.complete_prompt(&prompt, &params),
    )
    .await
    .ok()?
    .ok()?;
    parse_queries(&result.content, query)
}

fn parse_queries(raw: &str, query: &str) -> Option<Vec<String>> {
    let start = raw.find('[')?;
    let end = raw.rfind(']')?;
    if end <= start {
        return None;
    }
    let values = serde_json::from_str::<Vec<String>>(&raw[start..=end]).ok()?;
    let mut queries = vec![query.trim().to_string()];
    for value in values {
        let value = value.trim().to_string();
        if value.chars().count() >= 4
            && value.chars().count() <= 140
            && !queries
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&value))
        {
            queries.push(value);
        }
        if queries.len() >= 4 {
            break;
        }
    }
    if queries.len() < 3 {
        None
    } else {
        Some(queries)
    }
}

async fn plan_with_main(engine: &EngineClient, query: &str) -> Plan {
    let fallback = vec![
        query.trim().to_string(),
        format!("{} обзор", query.trim()),
        format!("{} сравнение", query.trim()),
    ];
    let prompt = format!(
        "Ты — поисковый планировщик. Разбей исследовательский вопрос на 3 коротких поисковых запроса на русском языке. \
         Запросы должны дополнять друг друга, без воды. Верни только JSON-массив строк, например:[\"запрос 1\",\"запрос 2\",\"запрос 3\"]\n\
         Вопрос: {query}"
    );
    let messages = vec![
        ChatTurn::system("Ты отвечаешь только JSON-массивом строк. Без пояснений."),
        ChatTurn::user(prompt),
    ];
    let params = GenParams {
        temperature: 0.35,
        top_p: 0.9,
        max_tokens: 96,
    };
    let result =
        tokio::time::timeout(Duration::from_secs(6), engine.complete(&messages, &params)).await;
    let Ok(Ok(result)) = result else {
        return Plan {
            queries: fallback,
            planner: "эвристика",
        };
    };
    match parse_queries(&result.content, query) {
        Some(queries) => Plan {
            queries,
            planner: "Qwen",
        },
        None => Plan {
            queries: fallback,
            planner: "эвристика",
        },
    }
}

fn select_sources(mut sources: Vec<Source>, target: usize, mode: &str) -> Vec<Source> {
    let max_per_domain = if mode == "research" { 3 } else { 2 };
    let mut domain_count: HashMap<String, usize> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut selected = Vec::new();
    let mut skipped = Vec::new();

    for source in sources.drain(..) {
        if selected.len() >= target {
            break;
        }
        if blocked_domain(&source.domain) || !seen.insert(source.url.clone()) {
            continue;
        }
        let count = domain_count.entry(source.domain.clone()).or_insert(0);
        if *count >= max_per_domain {
            skipped.push(source);
            continue;
        }
        *count += 1;
        selected.push(source);
    }
    if selected.len() < target {
        for source in skipped {
            if selected.len() >= target {
                break;
            }
            if blocked_domain(&source.domain) {
                continue;
            }
            selected.push(source);
        }
    }
    selected
}

fn blocked_domain(domain: &str) -> bool {
    const BLOCKED: &[&str] = &[
        "facebook.com",
        "instagram.com",
        "pinterest.com",
        "tiktok.com",
        "x.com",
        "twitter.com",
        "linkedin.com",
        "youtube.com",
        "google.com",
        "bing.com",
        "duckduckgo.com",
    ];
    BLOCKED
        .iter()
        .any(|blocked| domain == *blocked || domain.ends_with(&format!(".{blocked}")))
}

fn rank_sources(mut sources: Vec<Source>, query: &str) -> Vec<Source> {
    let tokens = query_tokens(query);
    for source in &mut sources {
        let title = source.title.to_lowercase();
        let body = format!(
            "{} {}",
            source.snippet.to_lowercase(),
            source
                .content
                .as_deref()
                .unwrap_or("")
                .chars()
                .take(4000)
                .collect::<String>()
                .to_lowercase()
        );
        let mut hits = 0.0;
        for token in &tokens {
            if title.contains(token) {
                hits += 1.0;
            } else if body.contains(token) {
                hits += 0.55;
            }
        }
        let overlap = if tokens.is_empty() {
            0.5
        } else {
            (hits / tokens.len() as f64).min(1.0)
        };
        let mut score = source.score * 0.55 + overlap * 0.45;
        if source.content.is_some() {
            score += 0.08;
        }
        if source.domain.contains("wikipedia.org") {
            score += 0.04;
        }
        source.score = (score * 100.0).round() / 100.0;
    }
    sources.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    sources
}

fn coverage_note(query: &str, sources: &[Source]) -> Option<String> {
    let entities = query_entities(query);
    if entities.is_empty() || sources.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    let mut missing = Vec::new();
    for entity in &entities {
        let count = sources
            .iter()
            .filter(|source| source_mentions_entity(source, entity))
            .count();
        parts.push(format!("«{entity}» — {count} из {}", sources.len()));
        if count == 0 {
            missing.push(entity.clone());
        }
    }
    let mut note = format!(
        "Упоминания сущностей вопроса в источниках: {}.",
        parts.join("; ")
    );
    if !missing.is_empty() {
        note.push_str(&format!(
            " Сущности {} не упомянуты ни в одном источнике: не делай выводов о них и прямо скажи, что данных нет.",
            missing
                .iter()
                .map(|entity| format!("«{entity}»"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Some(note)
}

fn query_entities(query: &str) -> Vec<String> {
    static PAIR: OnceLock<Regex> = OnceLock::new();
    static ALNUM: OnceLock<Regex> = OnceLock::new();
    let pair = PAIR.get_or_init(|| {
        Regex::new(r"\b([A-Z][A-Za-z0-9-]{1,})\s+(\d{2,4}[A-Za-z0-9-]*)\b")
            .expect("entity pair regex")
    });
    let alnum = ALNUM.get_or_init(|| {
        Regex::new(r"\b([A-Za-z]{1,}[0-9][A-Za-z0-9.-]*)\b").expect("entity token regex")
    });

    let mut entities: Vec<String> = Vec::new();
    let mut covered: Vec<(usize, usize)> = Vec::new();
    for captures in pair.captures_iter(query) {
        let whole = captures.get(0).expect("pair");
        let entity = format!("{} {}", &captures[1], &captures[2]);
        if !entities.iter().any(|existing| existing == &entity) {
            entities.push(entity);
        }
        covered.push((whole.start(), whole.end()));
    }
    for captures in alnum.captures_iter(query) {
        let whole = captures.get(0).expect("token");
        if covered
            .iter()
            .any(|(start, end)| whole.start() < *end && whole.end() > *start)
        {
            continue;
        }
        let token = captures[1].to_string();
        if !entities
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&token))
        {
            entities.push(token);
        }
    }
    entities.truncate(4);
    entities
}

fn source_mentions_entity(source: &Source, entity: &str) -> bool {
    let mut text = format!(
        "{} {} {}",
        source.title,
        source.snippet,
        source.content.as_deref().unwrap_or("")
    )
    .to_lowercase()
    .replace('\u{a0}', " ");
    text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let needle = entity.to_lowercase();
    if text.contains(&needle) {
        return true;
    }
    let compact_needle: String = needle.chars().filter(|c| !c.is_whitespace()).collect();
    text.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .contains(&compact_needle)
}

fn query_tokens(query: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "что",
        "как",
        "для",
        "или",
        "это",
        "чем",
        "при",
        "над",
        "под",
        "без",
        "про",
        "the",
        "and",
        "with",
        "from",
        "that",
        "this",
        "какие",
        "какой",
        "почему",
        "когда",
        "нужно",
        "можно",
        "есть",
        "быть",
        "все",
        "всё",
    ];
    let mut tokens: Vec<String> = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| token.chars().count() >= 3 && !STOP.contains(token))
        .map(str::to_string)
        .collect();
    tokens.sort();
    tokens.dedup();
    tokens.truncate(12);
    tokens
}

fn meta_sources(sources: &[Source]) -> Vec<Source> {
    sources
        .iter()
        .map(|source| {
            let mut source = source.clone();
            source.content = None;
            source
        })
        .collect()
}
