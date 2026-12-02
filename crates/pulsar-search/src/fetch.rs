use anyhow::{bail, Context, Result};
use encoding_rs::{Encoding, UTF_8, WINDOWS_1251};
use futures_util::StreamExt;
use regex::Regex;
use reqwest::header::CONTENT_TYPE;
use reqwest::Client;
use scraper::{ElementRef, Html, Selector};
use std::sync::OnceLock;
use url::Url;

const MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_TEXT_CHARS: usize = 30_000;

#[derive(Clone, Debug)]
pub struct FetchedPage {
    pub url: String,
    pub title: String,
    pub text: String,
    pub snippet: String,
    pub published: Option<String>,
    pub domain: String,
}

pub async fn fetch_page(client: &Client, raw_url: &str) -> Result<FetchedPage> {
    let url = Url::parse(raw_url).context("invalid url")?;
    if url.scheme() != "http" && url.scheme() != "https" {
        bail!("только http/https");
    }

    let response = client.get(url.clone()).send().await?;
    if !response.status().is_success() {
        bail!("HTTP {}", response.status());
    }
    let final_url = response.url().clone();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let lower = content_type.to_ascii_lowercase();
    if lower.contains("pdf")
        || lower.contains("image/")
        || lower.contains("video/")
        || lower.contains("audio/")
        || lower.contains("octet-stream")
    {
        bail!("формат не индексируется");
    }
    if !lower.is_empty()
        && !lower.contains("html")
        && !lower.contains("xml")
        && !lower.contains("text/plain")
        && !lower.contains("json")
    {
        bail!("не текстовая страница");
    }

    if let Some(length) = response.content_length() {
        if length as usize > MAX_BYTES * 2 {
            bail!("страница слишком большая");
        }
    }

    let mut stream = response.bytes_stream();
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        let remaining = MAX_BYTES.saturating_sub(bytes.len());
        if remaining == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
    }
    if bytes.is_empty() {
        bail!("пустой ответ");
    }

    let html = decode_html(&bytes, &content_type);
    let extracted = extract(&html, final_url.as_str())?;
    if extracted.text.chars().count() < 120 {
        bail!("мало текста для чтения");
    }
    let domain = Url::parse(&extracted.url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_else(|| "источник".into());
    Ok(FetchedPage {
        url: extracted.url,
        title: extracted.title,
        text: extracted.text,
        snippet: extracted.snippet,
        published: extracted.published,
        domain,
    })
}

struct Extracted {
    url: String,
    title: String,
    text: String,
    snippet: String,
    published: Option<String>,
}

fn extract(html: &str, url: &str) -> Result<Extracted> {
    let document = Html::parse_document(html);

    let title = meta_content(&document, "og:title")
        .or_else(|| meta_content(&document, "twitter:title"))
        .or_else(|| {
            Selector::parse("title")
                .ok()
                .and_then(|sel| document.select(&sel).next())
                .map(|el| normalize(&el.text().collect::<Vec<_>>().join(" ")))
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            Url::parse(url)
                .ok()
                .and_then(|u| {
                    u.host_str()
                        .map(|h| h.trim_start_matches("www.").to_string())
                })
                .unwrap_or_else(|| "Без заголовка".into())
        });
    let title = if title.chars().count() > 220 {
        title.chars().take(220).collect::<String>() + "…"
    } else {
        title
    };

    let published = meta_content(&document, "article:published_time")
        .or_else(|| meta_content(&document, "date"))
        .or_else(|| meta_content(&document, "pubdate"))
        .or_else(|| {
            Selector::parse("time[datetime]")
                .ok()
                .and_then(|sel| document.select(&sel).next())
                .and_then(|el| el.value().attr("datetime").map(str::to_string))
        })
        .map(|value| {
            let date = value.trim();
            if date.len() >= 10 {
                date.chars().take(10).collect::<String>()
            } else {
                date.to_string()
            }
        })
        .filter(|value| {
            value
                .chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
        });

    let body = Selector::parse("body")
        .ok()
        .and_then(|sel| document.select(&sel).next());

    let mut candidates: Vec<ElementRef<'_>> = Vec::new();
    for selector in [
        "article",
        "main",
        "[role=main]",
        ".post-content",
        ".article-content",
        ".entry-content",
        "#content",
    ] {
        if let Ok(sel) = Selector::parse(selector) {
            for el in document.select(&sel).take(3) {
                candidates.push(el);
            }
        }
    }
    if let Some(body) = body {
        candidates.push(body);
    }

    let mut best_text = String::new();
    let mut best_len = 0usize;
    for candidate in candidates {
        let text = collect_text(candidate);
        let len = text.chars().count();
        if len > best_len {
            best_len = len;
            best_text = text;
        }
        if len > 2400 {
            break;
        }
    }
    if best_len < 160 {
        if let Some(body) = body {
            best_text = collect_text(body);
        }
    }

    let text = if best_text.chars().count() > MAX_TEXT_CHARS {
        best_text.chars().take(MAX_TEXT_CHARS).collect::<String>()
    } else {
        best_text
    };
    if text.trim().is_empty() {
        bail!("не удалось извлечь текст");
    }

    let description = meta_content(&document, "og:description")
        .or_else(|| meta_content(&document, "description"))
        .map(|value| normalize(&value))
        .filter(|value| value.chars().count() > 30);
    let snippet = description.unwrap_or_else(|| {
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if flat.chars().count() > 260 {
            flat.chars().take(260).collect::<String>() + "…"
        } else {
            flat
        }
    });

    Ok(Extracted {
        url: url.to_string(),
        title,
        text,
        snippet,
        published,
    })
}

fn collect_text(root: ElementRef<'_>) -> String {
    let Ok(selector) =
        Selector::parse("p, h1, h2, h3, h4, h5, li, blockquote, pre, td, figcaption")
    else {
        return String::new();
    };
    let mut blocks: Vec<String> = Vec::new();
    let mut total = 0usize;
    for element in root.select(&selector) {
        if is_unwanted(&element) {
            continue;
        }
        let text = normalize(&element.text().collect::<Vec<_>>().join(" "));
        if text.is_empty() {
            continue;
        }
        let is_heading = matches!(element.value().name(), "h1" | "h2" | "h3" | "h4" | "h5");
        if !is_heading && text.chars().count() < 18 {
            continue;
        }
        if blocks.last().map(|last| last == &text).unwrap_or(false) {
            continue;
        }
        total += text.chars().count();
        blocks.push(text);
        if total >= MAX_TEXT_CHARS {
            break;
        }
    }
    blocks.join("\n")
}

fn is_unwanted(element: &ElementRef<'_>) -> bool {
    let mut current = Some(*element);
    while let Some(node) = current {
        let value = node.value();
        if matches!(
            value.name(),
            "script"
                | "style"
                | "noscript"
                | "nav"
                | "footer"
                | "aside"
                | "form"
                | "svg"
                | "iframe"
                | "button"
                | "select"
                | "textarea"
                | "figure"
        ) {
            return true;
        }
        let marker = format!(
            "{} {}",
            value.attr("class").unwrap_or(""),
            value.attr("id").unwrap_or("")
        )
        .to_ascii_lowercase();
        if [
            "nav",
            "menu",
            "footer",
            "header",
            "sidebar",
            "cookie",
            "banner",
            "advert",
            "promo",
            "share",
            "comment",
            "related",
            "popup",
            "modal",
            "breadcrumb",
            "subscribe",
            "newsletter",
        ]
        .iter()
        .any(|needle| marker.contains(needle))
        {
            return true;
        }
        if matches!(value.name(), "article" | "main" | "body" | "html") {
            return false;
        }
        current = node.parent().and_then(ElementRef::wrap);
    }
    false
}

fn meta_content(document: &Html, key: &str) -> Option<String> {
    let selector = Selector::parse("meta").ok()?;
    for meta in document.select(&selector) {
        let matches = meta
            .value()
            .attr("property")
            .map(|value| value.eq_ignore_ascii_case(key))
            .unwrap_or(false)
            || meta
                .value()
                .attr("name")
                .map(|value| value.eq_ignore_ascii_case(key))
                .unwrap_or(false);
        if matches {
            if let Some(content) = meta.value().attr("content") {
                let content = normalize(content);
                if !content.is_empty() {
                    return Some(content);
                }
            }
        }
    }
    None
}

fn normalize(raw: &str) -> String {
    let decoded = html_escape::decode_html_entities(raw);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_html(bytes: &[u8], content_type: &str) -> String {
    let mut label: Option<String> = None;
    if let Some(captures) = charset_regex().captures(content_type) {
        label = Some(captures[1].to_string());
    }
    if label.is_none() {
        let sniff = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
        if let Some(captures) = charset_regex().captures(&sniff) {
            label = Some(captures[1].to_string());
        }
    }

    let encoding = label
        .as_deref()
        .and_then(|label| Encoding::for_label(label.as_bytes()))
        .unwrap_or(UTF_8);
    let (decoded, _, had_errors) = encoding.decode(bytes);
    if had_errors && encoding != WINDOWS_1251 {
        let (fallback, _, fallback_errors) = WINDOWS_1251.decode(bytes);
        if !fallback_errors {
            return fallback.into_owned();
        }
    }
    decoded.into_owned()
}

fn charset_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r#"(?i)charset\s*=\s*["']?\s*([a-z0-9_\-]+)"#).expect("charset regex")
    })
}
