use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{bail, Result};
use futures_util::StreamExt;
use reqwest::Client;
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, Serialize)]
pub struct ChatTurn {
    pub role: String,
    pub content: String,
}

impl ChatTurn {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: content.into(),
        }
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: content.into(),
        }
    }
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".into(),
            content: content.into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct GenParams {
    pub temperature: f64,
    pub top_p: f64,
    pub max_tokens: u32,
}

impl Default for GenParams {
    fn default() -> Self {
        Self {
            temperature: 0.55,
            top_p: 0.92,
            max_tokens: 2048,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GenResult {
    pub content: String,
    pub cancelled: bool,
    pub tokens_per_second: Option<f64>,
    pub completion_tokens: Option<u64>,
    pub prompt_tokens: Option<u64>,
    pub prompt_tokens_per_second: Option<f64>,
    pub time_to_first_token_ms: Option<u64>,
}

#[derive(Clone)]
pub struct EngineClient {
    base: String,
    client: Client,
}

impl EngineClient {
    pub fn new(port: u16) -> Self {
        let client = Client::builder()
            .connect_timeout(std::time::Duration::from_secs(5))
            .timeout(std::time::Duration::from_secs(300))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            base: format!("http://127.0.0.1:{port}"),
            client,
        }
    }

    pub async fn health(&self) -> bool {
        match self
            .client
            .get(format!("{}/health", self.base))
            .timeout(std::time::Duration::from_secs(2))
            .send()
            .await
        {
            Ok(response) => response.status().is_success(),
            Err(_) => false,
        }
    }

    pub async fn complete(&self, messages: &[ChatTurn], params: &GenParams) -> Result<GenResult> {
        let response = self
            .client
            .post(format!("{}/v1/chat/completions", self.base))
            .json(&serde_json::json!({
                "model": "pulsar",
                "messages": messages,
                "temperature": params.temperature,
                "top_p": params.top_p,
                "max_tokens": params.max_tokens,
                "stream": false,
                "cache_prompt": true,
            }))
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            bail!("движок ответил {status}: {}", trim_body(&body));
        }
        let json: Value = response.json().await?;
        let content = json["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let timing = json["timings"]["predicted_per_second"].as_f64();
        let completion_tokens = json["usage"]["completion_tokens"].as_u64();
        Ok(GenResult {
            content,
            cancelled: false,
            tokens_per_second: timing,
            completion_tokens,
            prompt_tokens: json["usage"]["prompt_tokens"].as_u64(),
            prompt_tokens_per_second: json["timings"]["prompt_per_second"].as_f64(),
            time_to_first_token_ms: None,
        })
    }

    /// Raw completion for models that are not chat-tuned (Pulsar-Scout).
    pub async fn complete_prompt(&self, prompt: &str, params: &GenParams) -> Result<GenResult> {
        let response = self
            .client
            .post(format!("{}/completion", self.base))
            .json(&serde_json::json!({
                "prompt": prompt,
                "n_predict": params.max_tokens,
                "temperature": params.temperature,
                "top_p": params.top_p,
                "stream": false,
                "cache_prompt": false,
                "stop": ["</s>"],
            }))
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            bail!("движок ответил {status}: {}", trim_body(&body));
        }
        let json: Value = response.json().await?;
        let content = json["content"].as_str().unwrap_or("").to_string();
        let timing = json["timings"]["predicted_per_second"].as_f64();
        let completion_tokens = json["tokens_predicted"].as_u64();
        Ok(GenResult {
            content,
            cancelled: false,
            tokens_per_second: timing,
            completion_tokens,
            prompt_tokens: json["tokens_evaluated"].as_u64(),
            prompt_tokens_per_second: json["timings"]["prompt_per_second"].as_f64(),
            time_to_first_token_ms: None,
        })
    }

    pub async fn stream(
        &self,
        messages: &[ChatTurn],
        params: &GenParams,
        cancel: &AtomicBool,
        mut on_token: impl FnMut(&str),
    ) -> Result<GenResult> {
        let started = Instant::now();
        let response = self
            .client
            .post(format!("{}/v1/chat/completions", self.base))
            .json(&serde_json::json!({
                "model": "pulsar",
                "messages": messages,
                "temperature": params.temperature,
                "top_p": params.top_p,
                "max_tokens": params.max_tokens,
                "stream": true,
                "stream_options": { "include_usage": true },
                "cache_prompt": true,
            }))
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            bail!("движок ответил {status}: {}", trim_body(&body));
        }

        let mut stream = response.bytes_stream();
        let mut buffer: Vec<u8> = Vec::new();
        let mut content = String::new();
        let mut cancelled = false;
        let mut finished = false;
        let mut tokens_per_second = None;
        let mut completion_tokens = None;
        let mut prompt_tokens = None;
        let mut prompt_tokens_per_second = None;
        let mut first_token_at: Option<Instant> = None;

        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(error) => {
                    if content.is_empty() {
                        return Err(error.into());
                    }
                    break;
                }
            };
            buffer.extend_from_slice(&chunk);
            while let Some(newline) = buffer.iter().position(|byte| *byte == b'\n') {
                let raw: Vec<u8> = buffer.drain(..=newline).collect();
                let line = String::from_utf8_lossy(&raw);
                let line = line.trim();
                let Some(data) = line.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data.is_empty() {
                    continue;
                }
                if data == "[DONE]" {
                    finished = true;
                    break;
                }
                let Ok(value) = serde_json::from_str::<Value>(data) else {
                    continue;
                };
                if let Some(delta) = value["choices"][0]["delta"]["content"].as_str() {
                    if !delta.is_empty() {
                        if first_token_at.is_none() {
                            first_token_at = Some(Instant::now());
                        }
                        content.push_str(delta);
                        on_token(delta);
                    }
                }
                if let Some(speed) = value["timings"]["predicted_per_second"].as_f64() {
                    tokens_per_second = Some(speed);
                }
                if let Some(speed) = value["timings"]["prompt_per_second"].as_f64() {
                    prompt_tokens_per_second = Some(speed);
                }
                if let Some(tokens) = value["usage"]["completion_tokens"].as_u64() {
                    completion_tokens = Some(tokens);
                }
                if let Some(tokens) = value["usage"]["prompt_tokens"].as_u64() {
                    prompt_tokens = Some(tokens);
                }
            }
            if finished {
                break;
            }
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
        }

        let elapsed = started.elapsed().as_secs_f64();
        let ttft_ms = first_token_at.map(|at| at.duration_since(started).as_millis() as u64);
        let generation_elapsed = first_token_at
            .map(|at| at.elapsed().as_secs_f64())
            .unwrap_or(elapsed);
        if tokens_per_second.is_none() && generation_elapsed > 0.0 {
            let estimate = completion_tokens
                .map(|tokens| tokens as f64)
                .unwrap_or_else(|| (content.chars().count() as f64 / 3.6).max(1.0));
            tokens_per_second = Some(estimate / generation_elapsed);
        }
        if prompt_tokens_per_second.is_none() {
            if let (Some(tokens), Some(ttft)) = (prompt_tokens, ttft_ms) {
                if ttft > 0 {
                    prompt_tokens_per_second = Some(tokens as f64 / (ttft as f64 / 1000.0));
                }
            }
        }

        Ok(GenResult {
            content,
            cancelled,
            tokens_per_second,
            completion_tokens,
            prompt_tokens,
            prompt_tokens_per_second,
            time_to_first_token_ms: ttft_ms,
        })
    }
}

fn trim_body(body: &str) -> String {
    let body = body.trim();
    if body.chars().count() > 240 {
        body.chars().take(240).collect::<String>() + "…"
    } else {
        body.to_string()
    }
}
