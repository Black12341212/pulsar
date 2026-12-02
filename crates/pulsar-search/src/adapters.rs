use anyhow::{bail, Result};
use chrono::DateTime;
use regex::Regex;
use reqwest::Client;
use scraper::{Html, Selector};
use std::sync::Arc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use url::Url;

#[derive(Clone, Debug)]
pub struct RawResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub published: Option<String>,
    pub adapter: String,
}

fn re(pattern: &str) -> &'static Regex {
    static CACHE: OnceLock<std::sync::Mutex<std::collections::HashMap<String, &'static Regex>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = cache.lock().unwrap();
    if let Some(found) = guard.get(pattern) {
        return found;
    }
    let compiled: &'static Regex = Box::leak(Box::new(Regex::new(pattern).unwrap()));
    guard.insert(pattern.to_string(), compiled);
    compiled
}

pub async fn duckduckgo(client: &Client, query: &str) -> Result<Vec<RawResult>> {
    let response = client
        .get("https://html.duckduckgo.com/html/")
        .query(&[("q", query), ("kl", "ru-ru")])
        .send()
        .await?;
    if !response.status().is_success() {
        bail!("DuckDuckGo: HTTP {}", response.status());
    }
    let body = response.text().await?;
    if body.contains("anomaly-modal") || body.contains("bots use DuckDuckGo") {
        bail!("DuckDuckGo: временно ограничил запросы");
    }
    let document = Html::parse_document(&body);
    let result_sel = Selector::parse(".result").unwrap();
    let link_sel = Selector::parse(".result__a").unwrap();
    let snippet_sel = Selector::parse(".result__snippet").unwrap();

    let mut out = Vec::new();
    for result in document.select(&result_sel) {
        let Some(link) = result.select(&link_sel).next() else {
            continue;
        };
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(url) = decode_ddg_url(href) else {
            continue;
        };
        let title = text_of(link);
        if title.is_empty() {
            continue;
        }
        let snippet = result
            .select(&snippet_sel)
            .next()
            .map(text_of)
            .unwrap_or_default();
        out.push(RawResult {
            title,
            url,
            snippet,
            published: None,
            adapter: "duckduckgo".into(),
        });
        if out.len() >= 12 {
            break;
        }
    }
    Ok(out)
}

pub async fn bing(client: &Client, query: &str) -> Result<Vec<RawResult>> {
    let response = client
        .get("https://www.bing.com/search")
        .query(&[
            ("q", query),
            ("setlang", "ru"),
            ("mkt", "ru-RU"),
            ("count", "12"),
        ])
        .send()
        .await?;
    if !response.status().is_success() {
        bail!("Bing: HTTP {}", response.status());
    }
    let body = response.text().await?;
    let document = Html::parse_document(&body);
    let item_sel = Selector::parse("li.b_algo").unwrap();
    let link_sel = Selector::parse("h2 a").unwrap();
    let snippet_sel = Selector::parse(".b_caption p, .b_snippet").unwrap();

    let mut out = Vec::new();
    for item in document.select(&item_sel) {
        let Some(link) = item.select(&link_sel).next() else {
            continue;
        };
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        if !href.starts_with("http") {
            continue;
        }
        let title = text_of(link);
        if title.is_empty() {
            continue;
        }
        let snippet = item
            .select(&snippet_sel)
            .next()
            .map(text_of)
            .unwrap_or_default();
        out.push(RawResult {
            title,
            url: href.to_string(),
            snippet,
            published: None,
            adapter: "bing".into(),
        });
        if out.len() >= 12 {
            break;
        }
    }
    Ok(out)
}

/// Wikimedia throttles bursts from anonymous clients (10 requests per minute
/// without a contact User-Agent in 2026). The gate spaces calls across the
/// whole search; the adapter itself tries at most two candidates per question.
#[derive(Clone)]
pub struct WikiGate(Arc<tokio::sync::Mutex<Instant>>);

impl WikiGate {
    pub fn new() -> Self {
        Self(Arc::new(tokio::sync::Mutex::new(
            Instant::now() - Duration::from_secs(1),
        )))
    }

    pub async fn wait(&self) {
        const SPACING: Duration = Duration::from_millis(1000);
        let mut last = self.0.lock().await;
        let elapsed = last.elapsed();
        if elapsed < SPACING {
            tokio::time::sleep(SPACING - elapsed).await;
        }
        *last = Instant::now();
    }
}

pub async fn wikipedia(client: &Client, gate: &WikiGate, query: &str) -> Result<Vec<RawResult>> {
    let tokens = search_tokens(query);
    let anchor = wikipedia_anchor(query, &tokens);
    let required = anchor
        .as_ref()
        .filter(|(_, strong)| *strong)
        .map(|(anchor, _)| anchor.as_str());
    let mut out = Vec::new();
    let mut first_error = None;
    for candidate in wikipedia_candidates(query, &tokens, anchor.as_ref())
        .into_iter()
        .take(2)
    {
        let lang = wikipedia_lang_for(&candidate);
        match wikipedia_lang(client, gate, &candidate, lang, &tokens, required).await {
            Ok(mut items) => out.append(&mut items),
            Err(error) => {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
        if !out.is_empty() {
            return Ok(out);
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }
    Ok(out)
}

/// Wikipedia's full-text search treats terms as AND and is fuzzy. The old
/// "a OR b OR c" fallback matched any common word and pulled in unrelated
/// pages, so candidates now narrow down instead of widening. A technical
/// term or proper noun is the best entry point; short token phrases and the
/// exact question are fallbacks.
fn wikipedia_candidates(
    query: &str,
    tokens: &[String],
    anchor: Option<&(String, bool)>,
) -> Vec<String> {
    let query = query
        .trim()
        .trim_end_matches(|c: char| matches!(c, '?' | '!' | '.'));
    let mut out: Vec<String> = Vec::new();
    if let Some((anchor, true)) = anchor {
        let technical = anchor.contains('.') || anchor.chars().any(|c| c.is_ascii_digit());
        if !technical {
            if let Some(version) = tokens.iter().find(|token| {
                token.chars().any(|c| c.is_ascii_digit())
                    && !token.chars().any(|c| c.is_alphabetic())
            }) {
                out.push(format!("{anchor} {version}"));
            }
        }
        out.push(anchor.clone());
    }
    if tokens.len() >= 2 {
        out.push(tokens[..tokens.len().min(3)].join(" "));
    }
    out.push(query.to_string());
    if let Some((anchor, false)) = anchor {
        out.push(anchor.clone());
    }
    out.into_iter()
        .filter(|candidate| !candidate.is_empty())
        .fold(Vec::new(), |mut unique: Vec<String>, candidate| {
            if !unique
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&candidate))
            {
                unique.push(candidate);
            }
            unique
        })
}

/// Returns the most specific term and whether it is a strong anchor
/// (a technical term or a proper noun rather than just the longest word).
fn wikipedia_anchor(query: &str, tokens: &[String]) -> Option<(String, bool)> {
    if let Some(token) = tokens.iter().find(|token| {
        let has_alpha = token.chars().any(|c| c.is_alphabetic());
        let has_digit = token.chars().any(|c| c.is_ascii_digit());
        (token.contains('.') && has_alpha) || (has_alpha && has_digit)
    }) {
        return Some((token.clone(), true));
    }
    for (index, word) in query.split_whitespace().enumerate() {
        if index == 0 {
            continue;
        }
        let cleaned = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != '-');
        let Some(first) = cleaned.chars().next() else {
            continue;
        };
        if first.is_uppercase() && cleaned.chars().count() >= 3 {
            return Some((cleaned.to_lowercase(), true));
        }
    }
    let longest = tokens.iter().max_by_key(|token| token.chars().count())?;
    Some((longest.clone(), false))
}

fn wikipedia_lang_for(candidate: &str) -> &'static str {
    if candidate.chars().any(|c| c.is_ascii_alphabetic()) {
        "en"
    } else if candidate
        .chars()
        .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
    {
        "ru"
    } else {
        "en"
    }
}

fn search_tokens(query: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "или",
        "для",
        "как",
        "что",
        "это",
        "при",
        "над",
        "под",
        "без",
        "про",
        "чем",
        "кто",
        "где",
        "когда",
        "почему",
        "какой",
        "какие",
        "нужно",
        "можно",
        "есть",
        "все",
        "всё",
        "the",
        "and",
        "with",
        "from",
        "that",
        "this",
        "for",
        "how",
        "what",
        "why",
        "when",
        "which",
        "vs",
        "versus",
    ];
    let mut tokens: Vec<String> = Vec::new();
    for token in query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '.' && c != '-')
        .map(|token| {
            token
                .trim_matches(|c: char| c == '.' || c == '-')
                .to_string()
        })
        .filter(|token| token.chars().count() >= 3 && !STOP.contains(&token.as_str()))
    {
        if !tokens.iter().any(|existing| existing == &token) {
            tokens.push(token);
        }
        if tokens.len() >= 8 {
            break;
        }
    }
    tokens
}

async fn wikipedia_lang(
    client: &Client,
    gate: &WikiGate,
    query: &str,
    lang: &str,
    tokens: &[String],
    required: Option<&str>,
) -> Result<Vec<RawResult>> {
    gate.wait().await;
    let endpoint = format!("https://{lang}.wikipedia.org/w/api.php");
    let response = client
        .get(endpoint)
        .query(&[
            ("action", "query"),
            ("list", "search"),
            ("srsearch", query),
            ("format", "json"),
            ("srlimit", "2"),
            ("utf8", "1"),
        ])
        .send()
        .await?;
    if !response.status().is_success() {
        bail!("Wikipedia {lang}: HTTP {}", response.status());
    }
    let json: serde_json::Value = response.json().await?;
    let mut out = Vec::new();
    if let Some(items) = json["query"]["search"].as_array() {
        for item in items {
            let Some(title) = item["title"].as_str() else {
                continue;
            };
            let snippet = strip_html(item["snippet"].as_str().unwrap_or(""));
            if !wikipedia_relevant(title, &snippet, tokens, required) {
                continue;
            }
            let published = item["timestamp"]
                .as_str()
                .map(|ts| ts.chars().take(10).collect::<String>());
            let mut url = Url::parse(&format!("https://{lang}.wikipedia.org/wiki"))?;
            if let Ok(mut segments) = url.path_segments_mut() {
                segments.push(&title.replace(' ', "_"));
            }
            out.push(RawResult {
                title: title.replace('_', " "),
                url: url.to_string(),
                snippet,
                published,
                adapter: "wikipedia".into(),
            });
        }
    }
    Ok(out)
}

fn wikipedia_relevant(
    title: &str,
    snippet: &str,
    tokens: &[String],
    required: Option<&str>,
) -> bool {
    let lowered = title.to_lowercase();
    if lowered.contains("(значения)") || lowered.contains("(disambiguation)") {
        return false;
    }
    let haystack = format!("{} {}", lowered, snippet.to_lowercase());
    if let Some(required) = required {
        let prefix: String = required.chars().take(5).collect();
        if prefix.chars().count() >= 3 && !haystack.contains(&prefix) {
            return false;
        }
    }
    tokens.iter().any(|token| {
        let prefix: String = token.chars().take(5).collect();
        prefix.chars().count() >= 3 && haystack.contains(&prefix)
    })
}

pub async fn bing_news(client: &Client, query: &str) -> Result<Vec<RawResult>> {
    let response = client
        .get("https://www.bing.com/news/search")
        .query(&[
            ("q", query),
            ("format", "rss"),
            ("setlang", "ru"),
            ("mkt", "ru-RU"),
        ])
        .send()
        .await?;
    if !response.status().is_success() {
        bail!("Bing News: HTTP {}", response.status());
    }
    let body = response.text().await?;
    let item_re = re(r"(?s)<item>(.*?)</item>");
    let title_re = re(r"(?s)<title>(.*?)</title>");
    let link_re = re(r"(?s)<link>(.*?)</link>");
    let date_re = re(r"(?s)<pubDate>(.*?)</pubDate>");
    let description_re = re(r"(?s)<description>(.*?)</description>");
    let source_re = re(r"(?s)<News:Source>(.*?)</News:Source>");

    let mut out = Vec::new();
    for item in item_re.captures_iter(&body) {
        let block = &item[1];
        let Some(title_match) = title_re.captures(block) else {
            continue;
        };
        let Some(link_match) = link_re.captures(block) else {
            continue;
        };
        let title = clean_xml(&title_match[1]);
        let source = source_re
            .captures(block)
            .map(|c| clean_xml(&c[1]))
            .unwrap_or_default();
        let Some(url) = decode_bing_news_url(&clean_xml(&link_match[1])) else {
            continue;
        };
        if title.is_empty() {
            continue;
        }
        let published = date_re.captures(block).and_then(|c| {
            DateTime::parse_from_rfc2822(clean_xml(&c[1]).trim())
                .ok()
                .map(|date| date.format("%Y-%m-%d").to_string())
        });
        let description = description_re
            .captures(block)
            .map(|c| strip_html(&clean_xml(&c[1])))
            .unwrap_or_default();
        let snippet = if description.chars().count() > 40 {
            truncate_chars(&description, 260)
        } else if source.is_empty() {
            "Свежая публикация в Bing News".into()
        } else {
            format!("Свежая публикация: {source}")
        };
        out.push(RawResult {
            title,
            url,
            snippet,
            published,
            adapter: "news".into(),
        });
        if out.len() >= 10 {
            break;
        }
    }
    Ok(out)
}

fn decode_bing_news_url(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    if host.ends_with("bing.com") && url.path().contains("apiclick") {
        let target = url
            .query_pairs()
            .find(|(key, _)| key == "url")
            .map(|(_, value)| value.into_owned())?;
        let parsed = Url::parse(&target).ok()?;
        if parsed.scheme() == "http" || parsed.scheme() == "https" {
            return Some(parsed.to_string());
        }
        return None;
    }
    if host.ends_with("bing.com") {
        return None;
    }
    Some(url.to_string())
}

fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() > limit {
        text.chars().take(limit).collect::<String>() + "…"
    } else {
        text.to_string()
    }
}

fn text_of(element: scraper::ElementRef<'_>) -> String {
    html_escape::decode_html_entities(&element.text().collect::<Vec<_>>().join(" "))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_ddg_url(href: &str) -> Option<String> {
    let full = if href.starts_with("//") {
        format!("https:{href}")
    } else if href.starts_with('/') {
        format!("https://duckduckgo.com{href}")
    } else {
        href.to_string()
    };
    let url = Url::parse(&full).ok()?;
    if url
        .host_str()
        .map(|host| host.ends_with("duckduckgo.com"))
        .unwrap_or(false)
        && url.path().starts_with("/l/")
    {
        return url
            .query_pairs()
            .find(|(key, _)| key == "uddg")
            .map(|(_, value)| value.into_owned());
    }
    if url.path().starts_with("/y.js") {
        return None;
    }
    Some(full)
}

fn strip_html(raw: &str) -> String {
    let without = re(r"<[^>]+>").replace_all(raw, " ");
    html_escape::decode_html_entities(&without)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn clean_xml(raw: &str) -> String {
    let raw = raw.trim();
    let raw = raw
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
        .unwrap_or(raw);
    html_escape::decode_html_entities(raw).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidates(query: &str) -> Vec<String> {
        let tokens = search_tokens(query);
        let anchor = wikipedia_anchor(query, &tokens);
        wikipedia_candidates(query, &tokens, anchor.as_ref())
    }

    #[test]
    fn technical_anchor_is_the_first_candidate() {
        let query = "Vulkan или CUDA для llama.cpp на GTX 1650?";
        assert_eq!(
            candidates(query).first().map(String::as_str),
            Some("llama.cpp")
        );
    }

    #[test]
    fn proper_noun_anchors_a_russian_question() {
        let query = "Сколько естественных спутников у Марса?";
        assert_eq!(candidates(query).first().map(String::as_str), Some("марса"));
        assert_eq!(wikipedia_lang_for("марса"), "ru");
    }

    #[test]
    fn short_phrase_comes_before_the_full_question() {
        let query = "Почему небо синее?";
        assert_eq!(
            candidates(query).first().map(String::as_str),
            Some("небо синее")
        );
        assert_eq!(wikipedia_lang_for("небо синее"), "ru");
        assert_eq!(wikipedia_lang_for("llama.cpp"), "en");
    }

    #[test]
    fn version_numbers_do_not_override_the_subject() {
        let query = "Что нового в Python 3.14?";
        assert_eq!(
            candidates(query).first().map(String::as_str),
            Some("python 3.14")
        );
    }

    #[test]
    fn irrelevant_and_disambiguation_pages_are_dropped() {
        let tokens = search_tokens("llama.cpp новости");
        let required = Some("llama.cpp");
        assert!(!wikipedia_relevant(
            "Pinterest",
            "новости и идеи",
            &tokens,
            required
        ));
        assert!(!wikipedia_relevant(
            "Llama (значения)",
            "llama.cpp",
            &tokens,
            required
        ));
        assert!(wikipedia_relevant(
            "Llama.cpp",
            "open-source software",
            &tokens,
            required
        ));
    }

    #[test]
    fn or_queries_are_no_longer_generated() {
        let query = "Что нового в llama.cpp за неделю";
        assert!(candidates(query)
            .iter()
            .all(|candidate| !candidate.contains(" OR ")));
    }
}
