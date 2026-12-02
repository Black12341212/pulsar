pub mod adapters;
pub mod fetch;

use std::collections::HashMap;
use std::time::Instant;

use anyhow::Result;
use pulsar_core::{AdapterReport, SearchResponse, Source};
use reqwest::header::{ACCEPT, ACCEPT_LANGUAGE};
use reqwest::Client;
use sha2::{Digest, Sha256};
use url::Url;

use crate::adapters::RawResult;
use crate::fetch::FetchedPage;

#[derive(Clone)]
pub struct SearchEngine {
    client: Client,
    wiki: Client,
    wiki_gate: adapters::WikiGate,
}

impl SearchEngine {
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .user_agent(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36",
            )
            .timeout(std::time::Duration::from_secs(20))
            .connect_timeout(std::time::Duration::from_secs(8))
            .default_headers({
                let mut headers = reqwest::header::HeaderMap::new();
                headers.insert(
                    ACCEPT_LANGUAGE,
                    "ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7".parse().unwrap(),
                );
                headers.insert(
                    ACCEPT,
                    "text/html,application/xhtml+xml,application/json;q=0.9,*/*;q=0.8"
                        .parse()
                        .unwrap(),
                );
                headers
            })
            .build()?;
        // Wikimedia asks API clients to identify themselves. A descriptive
        // agent also avoids the throttling that a generic browser UA triggers.
        let wiki = Client::builder()
            .user_agent("Pulsar/0.1 (portable local research assistant)")
            .timeout(std::time::Duration::from_secs(20))
            .connect_timeout(std::time::Duration::from_secs(8))
            .default_headers({
                let mut headers = reqwest::header::HeaderMap::new();
                headers.insert(ACCEPT, "application/json".parse().unwrap());
                headers
            })
            .build()?;
        Ok(Self {
            client,
            wiki,
            wiki_gate: adapters::WikiGate::new(),
        })
    }

    pub async fn search(&self, queries: &[String], total_limit: usize) -> SearchResponse {
        let started = Instant::now();
        let mut cleaned: Vec<String> = Vec::new();
        for query in queries {
            let query = query.trim().to_string();
            if !query.is_empty()
                && !cleaned
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&query))
            {
                cleaned.push(query);
            }
        }
        if cleaned.is_empty() {
            return SearchResponse {
                sources: Vec::new(),
                queries: cleaned,
                duration_ms: 0,
                adapters: Vec::new(),
            };
        }

        let mut merged: HashMap<String, Merged> = HashMap::new();
        let mut reports: HashMap<String, AdapterReport> = HashMap::new();

        for (index, query) in cleaned.iter().enumerate() {
            // Wikipedia is an encyclopedic entry point, not a news engine:
            // query it once with the original question instead of repeating
            // it for every planned variation.
            let (ddg, bing, wiki, news) = tokio::join!(
                async { adapters::duckduckgo(&self.client, query).await },
                async { adapters::bing(&self.client, query).await },
                async {
                    if index == 0 {
                        adapters::wikipedia(&self.wiki, &self.wiki_gate, query).await
                    } else {
                        Ok(Vec::new())
                    }
                },
                async { adapters::bing_news(&self.client, query).await },
            );
            let lists = [
                ("DuckDuckGo", ddg, 1.0),
                ("Bing", bing, 0.9),
                ("Wikipedia", wiki, 0.55),
                ("Bing News", news, 0.8),
            ];
            for (name, result, weight) in lists {
                let report = reports.entry(name.to_string()).or_insert(AdapterReport {
                    name: name.to_string(),
                    count: 0,
                    error: None,
                });
                match result {
                    Ok(results) => {
                        report.count += results.len();
                        for (rank, item) in results.into_iter().enumerate() {
                            merge_result(&mut merged, item, rank, weight);
                        }
                    }
                    Err(error) => {
                        report.error = Some(short_error(&error));
                    }
                }
            }
        }

        let mut merged: Vec<Merged> = merged.into_values().collect();
        merged.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        merged.truncate(total_limit.max(1));

        let top = merged.first().map(|item| item.score).unwrap_or(1.0);
        let sources: Vec<Source> = merged
            .into_iter()
            .enumerate()
            .map(|(i, item)| Source {
                id: source_id(&item.url),
                index: i + 1,
                title: item.title,
                url: item.url,
                domain: domain_of(&item.href),
                snippet: item.snippet,
                content: None,
                published: item.published,
                score: if top > 0.0 { item.score / top } else { 0.0 },
                adapter: item.adapter,
                fetched: Some(false),
            })
            .collect();

        let mut adapters: Vec<AdapterReport> = reports.into_values().collect();
        adapters.sort_by(|a, b| a.name.cmp(&b.name));

        SearchResponse {
            sources,
            queries: cleaned,
            duration_ms: started.elapsed().as_millis() as u64,
            adapters,
        }
    }

    pub async fn fetch(&self, url: &str) -> Result<FetchedPage> {
        fetch::fetch_page(&self.client, url).await
    }
}

struct Merged {
    title: String,
    snippet: String,
    url: String,
    href: String,
    published: Option<String>,
    score: f64,
    adapter: String,
}

fn merge_result(merged: &mut HashMap<String, Merged>, item: RawResult, rank: usize, weight: f64) {
    let Some(normalized) = normalize_url(&item.url) else {
        return;
    };
    if search_engine_domain(&normalized) {
        return;
    }
    let contribution = weight / (45.0 + rank as f64);
    match merged.get_mut(&normalized) {
        Some(existing) => {
            existing.score += contribution;
            if existing.title.len() < item.title.len() {
                existing.title = item.title;
            }
            if existing.snippet.len() < item.snippet.len() {
                existing.snippet = item.snippet;
            }
            if existing.published.is_none() {
                existing.published = item.published;
            }
        }
        None => {
            merged.insert(
                normalized.clone(),
                Merged {
                    title: clean_title(&item.title),
                    snippet: item.snippet,
                    url: normalized,
                    href: item.url,
                    published: item.published,
                    score: contribution,
                    adapter: item.adapter,
                },
            );
        }
    }
}

pub fn normalize_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let mut url = Url::parse(raw).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    url.set_fragment(None);
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(key, _)| {
            let key = key.to_ascii_lowercase();
            !(key.starts_with("utm_")
                || matches!(
                    key.as_str(),
                    "fbclid" | "gclid" | "yclid" | "mc_cid" | "mc_eid" | "ref" | "ref_src"
                ))
        })
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in &kept {
        serializer.append_pair(key, value);
    }
    let query = serializer.finish();
    if query.is_empty() {
        url.set_query(None);
    } else {
        url.set_query(Some(&query));
    }
    let mut out = url.to_string();
    if out.ends_with('/') && url.path() == "/" {
        out.pop();
    }
    Some(out)
}

pub fn domain_of(raw: &str) -> String {
    Url::parse(raw)
        .ok()
        .and_then(|url| {
            url.host_str()
                .map(|host| host.trim_start_matches("www.").to_string())
        })
        .unwrap_or_else(|| raw.to_string())
}

fn search_engine_domain(raw: &str) -> bool {
    const BLOCKED: &[&str] = &[
        "bing.com",
        "google.com",
        "googleusercontent.com",
        "duckduckgo.com",
        "yandex.ru",
        "yandex.com",
        "search.yahoo.com",
        "news.google.com",
    ];
    let domain = domain_of(raw).to_ascii_lowercase();
    BLOCKED
        .iter()
        .any(|blocked| domain == *blocked || domain.ends_with(&format!(".{blocked}")))
}

pub fn source_id(url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    let digest = hasher.finalize();
    format!("{:x}", digest)[..16].to_string()
}

pub fn cache_key(queries: &[String], limit: usize) -> String {
    let mut hasher = Sha256::new();
    for query in queries {
        hasher.update(query.trim().to_lowercase().as_bytes());
        hasher.update([0]);
    }
    hasher.update(limit.to_string().as_bytes());
    format!("{:x}", hasher.finalize())
}

fn clean_title(raw: &str) -> String {
    let title = html_escape::decode_html_entities(raw)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if title.chars().count() > 220 {
        title.chars().take(220).collect::<String>() + "…"
    } else {
        title
    }
}

fn short_error(error: &anyhow::Error) -> String {
    let text = error.to_string();
    if text.chars().count() > 180 {
        text.chars().take(180).collect::<String>() + "…"
    } else {
        text
    }
}
