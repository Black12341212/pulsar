use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Source {
    pub id: String,
    pub index: usize,
    pub title: String,
    pub url: String,
    pub domain: String,
    pub snippet: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    pub score: f64,
    pub adapter: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fetched: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PipelineEvent {
    pub stage: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct MessageMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens_per_second: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_to_first_token_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_tokens_per_second: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completion_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pipeline: Vec<PipelineEvent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queries: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ChatMessage {
    pub id: String,
    pub session_id: String,
    pub role: String,
    pub content: String,
    pub created_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<MessageMeta>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub mode: String,
    pub pinned: bool,
    pub message_count: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ModelInfo {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub modified: i64,
    pub active: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AdapterReport {
    pub name: String,
    pub count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SearchResponse {
    pub sources: Vec<Source>,
    pub queries: Vec<String>,
    pub duration_ms: u64,
    pub adapters: Vec<AdapterReport>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LibraryStats {
    pub pages: i64,
    pub chunks: i64,
    pub bytes: i64,
    pub searches: i64,
    pub cache_hits: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LibraryPage {
    pub id: String,
    pub url: String,
    pub title: String,
    pub domain: String,
    pub snippet: String,
    pub fetched_at: i64,
    pub chunk_count: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ChatRequest {
    pub session_id: String,
    pub text: String,
    pub mode: String,
    pub search: bool,
    pub request_id: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ChatOutcome {
    pub message_id: String,
    pub content: String,
    pub meta: MessageMeta,
}
