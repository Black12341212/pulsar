use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::paths::AppPaths;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub model_path: Option<String>,
    pub ctx_size: u32,
    pub gpu_layers: Option<u32>,
    pub auto_gpu: bool,
    pub temperature: f64,
    pub top_p: f64,
    pub max_tokens: u32,
    pub search_enabled: bool,
    pub source_count: u32,
    pub research_sources: u32,
    pub language: String,
    pub engine_port: u16,
    pub engine_threads: u32,
    pub flash_attention: bool,
    pub kv_cache_quant: bool,
    pub theme: String,
    pub font_ui: String,
    pub font_reading: String,
    pub font_scale: f64,
    pub backdrop: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model_path: None,
            ctx_size: 8192,
            gpu_layers: Some(24),
            auto_gpu: true,
            temperature: 0.55,
            top_p: 0.92,
            max_tokens: 2048,
            search_enabled: true,
            source_count: 6,
            research_sources: 12,
            language: "ru".into(),
            engine_port: 8099,
            engine_threads: 6,
            flash_attention: true,
            kv_cache_quant: true,
            theme: "pulsar".into(),
            font_ui: "system".into(),
            font_reading: "system".into(),
            font_scale: 1.0,
            backdrop: true,
        }
    }
}

pub fn load_settings(paths: &AppPaths) -> Settings {
    let path = paths.settings_path();
    let mut settings = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| parse_settings(&raw))
        .unwrap_or_default();

    if settings.model_path.is_none() {
        settings.model_path = first_model(paths);
    }
    settings
}

fn parse_settings(raw: &str) -> Option<Settings> {
    // Editors on Windows often add a UTF-8 BOM; serde_json rejects it.
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    serde_json::from_str(raw).ok()
}

pub fn save_settings(paths: &AppPaths, settings: &Settings) -> anyhow::Result<()> {
    paths.ensure()?;
    let path = paths.settings_path();
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn first_model(paths: &AppPaths) -> Option<String> {
    let dir = std::fs::read_dir(&paths.models_dir).ok()?;
    let mut models: Vec<_> = dir
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("gguf"))
                .unwrap_or(false)
        })
        .collect();
    models.sort();
    models
        .into_iter()
        .next()
        .map(|path| path.to_string_lossy().to_string())
}

pub fn model_label(path: &str) -> String {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("local model");
    let lower = stem.to_ascii_lowercase();
    if lower.contains("qwen3-4b-instruct-2507") {
        let quant = if lower.contains("q4_k_m") {
            "Q4_K_M"
        } else {
            ""
        };
        return format!("Qwen3-4B-Instruct-2507 {quant}").trim().to_string();
    }
    if lower.contains("qwen3-4b") {
        return "Qwen3-4B".into();
    }
    stem.to_string()
}

#[cfg(test)]
mod tests {
    use super::parse_settings;

    const LEGACY: &str = r#"{
        "model_path": null,
        "ctx_size": 8192,
        "gpu_layers": 24,
        "auto_gpu": true,
        "temperature": 0.55,
        "top_p": 0.92,
        "max_tokens": 2048,
        "search_enabled": true,
        "source_count": 8,
        "research_sources": 16,
        "language": "ru",
        "engine_port": 8099,
        "engine_threads": 6,
        "flash_attention": true,
        "kv_cache_quant": true
    }"#;

    #[test]
    fn legacy_settings_without_appearance_still_load() {
        let settings = parse_settings(LEGACY).unwrap();
        assert_eq!(settings.gpu_layers, Some(24));
        assert_eq!(settings.source_count, 8);
        assert_eq!(settings.research_sources, 16);
        assert_eq!(settings.theme, "pulsar");
        assert_eq!(settings.font_ui, "system");
        assert_eq!(settings.font_reading, "system");
        assert_eq!(settings.font_scale, 1.0);
        assert!(settings.backdrop);
    }

    #[test]
    fn settings_with_utf8_bom_load() {
        let raw = format!("\u{feff}{LEGACY}");
        let settings = parse_settings(&raw).unwrap();
        assert_eq!(settings.source_count, 8);
    }
}
