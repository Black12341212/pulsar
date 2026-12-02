use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use pulsar_brain::{ChatJob, ChatSink, ChatTurn, EngineClient, GenParams};
use pulsar_core::{
    model_label, ChatMessage, ChatOutcome, ChatRequest, Database, LibraryPage, LibraryStats,
    MessageMeta, ModelInfo, PipelineEvent, Session, Settings, Source,
};
use pulsar_search::{cache_key, SearchEngine};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use crate::state::AppState;

#[derive(Serialize)]
pub struct AppInfo {
    version: String,
    root: String,
    data_dir: String,
    engine_dir: String,
    models_dir: String,
    db_path: String,
    webview2: Option<String>,
    os: String,
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> AppInfo {
    let paths = &state.paths;
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        root: paths.root.display().to_string(),
        data_dir: paths.data_dir.display().to_string(),
        engine_dir: paths.engine_dir.display().to_string(),
        models_dir: paths.models_dir.display().to_string(),
        db_path: paths.db_path.display().to_string(),
        webview2: webview2_version(),
        os: os_version(),
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state
        .settings
        .read()
        .map(|settings| settings.clone())
        .unwrap_or_default()
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<Settings, String> {
    pulsar_core::save_settings(&state.paths, &settings).map_err(|error| error.to_string())?;
    if let Ok(mut guard) = state.settings.write() {
        *guard = settings.clone();
    }
    Ok(settings)
}

#[tauri::command]
pub fn list_models(state: State<'_, AppState>) -> Result<Vec<ModelInfo>, String> {
    let active_path = state
        .settings
        .read()
        .ok()
        .and_then(|settings| settings.model_path.clone());
    let mut models = Vec::new();
    let dir = std::fs::read_dir(&state.paths.models_dir).map_err(|error| error.to_string())?;
    for entry in dir.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| extension.eq_ignore_ascii_case("gguf"))
            .unwrap_or(false)
        {
            continue;
        }
        let metadata = entry.metadata().ok();
        let size = metadata.as_ref().map(|meta| meta.len()).unwrap_or(0);
        let modified = metadata
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(0);
        let path_string = path.display().to_string();
        models.push(ModelInfo {
            name: path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("model.gguf")
                .to_string(),
            active: active_path.as_deref() == Some(path_string.as_str()),
            path: path_string,
            size,
            modified,
        });
    }
    models.sort_by_key(|model| std::cmp::Reverse(model.modified));
    Ok(models)
}

#[tauri::command]
pub async fn engine_status(
    state: State<'_, AppState>,
) -> Result<crate::engine::EngineStatus, String> {
    Ok(state.engine.status())
}

#[tauri::command]
pub async fn engine_start(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::engine::EngineStatus, String> {
    let settings = state
        .settings
        .read()
        .map(|settings| settings.clone())
        .unwrap_or_default();
    let status = state
        .engine
        .start(app.clone(), state.paths.clone(), settings.clone())
        .await;
    if status.state == "ready" || status.state == "starting" {
        start_scout(&app, &state, settings);
    }
    Ok(status)
}

fn start_scout(app: &AppHandle, state: &AppState, settings: Settings) {
    let scout = state.scout.clone();
    let app = app.clone();
    let paths = state.paths.clone();
    tauri::async_runtime::spawn(async move {
        scout.start(app, paths, settings).await;
    });
}

#[tauri::command]
pub async fn engine_stop(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::engine::EngineStatus, String> {
    let _ = state.scout.stop(&app).await;
    Ok(state.engine.stop(&app).await)
}

#[tauri::command]
pub async fn engine_restart(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::engine::EngineStatus, String> {
    let settings = state
        .settings
        .read()
        .map(|settings| settings.clone())
        .unwrap_or_default();
    let _ = state.scout.stop(&app).await;
    let status = state
        .engine
        .restart(app.clone(), state.paths.clone(), settings.clone())
        .await;
    if status.state == "ready" || status.state == "starting" {
        start_scout(&app, &state, settings);
    }
    Ok(status)
}

#[tauri::command]
pub fn list_sessions(state: State<'_, AppState>) -> Result<Vec<Session>, String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    db.list_sessions().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_messages(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<ChatMessage>, String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    db.list_messages(&session_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn create_session(
    state: State<'_, AppState>,
    title: Option<String>,
) -> Result<Session, String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    db.create_session(title.as_deref().unwrap_or("Новый запрос"), "answer")
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn rename_session(
    state: State<'_, AppState>,
    session_id: String,
    title: String,
) -> Result<Session, String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    db.rename_session(&session_id, &title)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Сессия не найдена".to_string())
}

#[tauri::command]
pub fn delete_session(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    db.delete_session(&session_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn search_sessions(state: State<'_, AppState>, query: String) -> Result<Vec<Session>, String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    db.search_sessions(&query)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn send_chat(
    app: AppHandle,
    state: State<'_, AppState>,
    req: ChatRequest,
) -> Result<serde_json::Value, String> {
    let status = state.engine.status();
    if status.state != "ready" {
        return Err(match status.state.as_str() {
            "starting" => "Движок ещё загружает модель".to_string(),
            "error" => status
                .message
                .unwrap_or_else(|| "Движок завершился с ошибкой".to_string()),
            _ => "Движок не запущен".to_string(),
        });
    }
    if req.text.trim().is_empty() {
        return Err("Пустой запрос".to_string());
    }

    let request_id = req.request_id.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut cancels) = state.cancels.lock() {
        cancels.insert(request_id.clone(), cancel.clone());
    }

    let state = state.inner().clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = run_chat(&app_handle, &state, req, cancel).await {
            let _ = app_handle.emit(
                "chat://error",
                serde_json::json!({ "request_id": request_id, "message": error }),
            );
        }
        if let Ok(mut cancels) = state.cancels.lock() {
            cancels.remove(&request_id);
        }
    });

    Ok(serde_json::json!({ "accepted": true }))
}

#[tauri::command]
pub fn cancel_chat(state: State<'_, AppState>, request_id: String) -> Result<(), String> {
    if let Ok(cancels) = state.cancels.lock() {
        if let Some(flag) = cancels.get(&request_id) {
            flag.store(true, Ordering::SeqCst);
        }
    }
    Ok(())
}

struct ChatEventSink {
    app: AppHandle,
    request_id: String,
}

impl ChatSink for ChatEventSink {
    fn pipeline(&self, event: &PipelineEvent) {
        let _ = self.app.emit(
            "chat://pipeline",
            serde_json::json!({
                "request_id": self.request_id,
                "stage": event.stage,
                "label": event.label,
                "detail": event.detail,
                "at": event.at,
            }),
        );
    }

    fn sources(&self, sources: &[Source]) {
        let cleaned: Vec<Source> = sources
            .iter()
            .map(|source| {
                let mut source = source.clone();
                source.content = None;
                source
            })
            .collect();
        let _ = self.app.emit(
            "chat://sources",
            serde_json::json!({ "request_id": self.request_id, "sources": cleaned }),
        );
    }

    fn token(&self, delta: &str) {
        if delta.is_empty() {
            return;
        }
        let _ = self.app.emit(
            "chat://token",
            serde_json::json!({ "request_id": self.request_id, "delta": delta }),
        );
    }
}

async fn run_chat(
    app: &AppHandle,
    state: &AppState,
    req: ChatRequest,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    let session = db
        .get_session(&req.session_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Сессия не найдена".to_string())?;

    let previous = db
        .recent_messages(&session.id, 8)
        .map_err(|error| error.to_string())?;
    let history: Vec<ChatTurn> = previous
        .into_iter()
        .filter(|message| message.role == "user" || message.role == "assistant")
        .map(|message| ChatTurn {
            role: message.role,
            content: message.content,
        })
        .collect();

    db.add_message(&session.id, "user", &req.text, None)
        .map_err(|error| error.to_string())?;
    let title = if session.message_count == 0 {
        Some(title_for(&req.text))
    } else {
        None
    };
    db.touch_session(&session.id, title.as_deref(), &req.mode)
        .map_err(|error| error.to_string())?;

    let settings = state
        .settings
        .read()
        .map(|settings| settings.clone())
        .unwrap_or_default();
    let status = state.engine.status();
    let port = status.port.unwrap_or(settings.engine_port);
    let model = status.model.clone().unwrap_or_else(|| {
        settings
            .model_path
            .as_deref()
            .map(model_label)
            .unwrap_or_else(|| "Локальная модель".into())
    });

    let job = ChatJob {
        text: req.text.clone(),
        mode: req.mode.clone(),
        settings,
        port,
        scout_port: state.scout.port_if_ready(),
        model,
        history,
        cancel,
    };
    let sink = ChatEventSink {
        app: app.clone(),
        request_id: req.request_id.clone(),
    };

    let result = pulsar_brain::run(job, state.paths.db_path.clone(), &sink).await;
    match result {
        Ok(result) => {
            let assistant = db
                .add_message(
                    &session.id,
                    "assistant",
                    &result.content,
                    Some(&result.meta),
                )
                .map_err(|error| error.to_string())?;
            db.touch_session(&session.id, None, &req.mode)
                .map_err(|error| error.to_string())?;
            if let Some(error) = result.error {
                let _ = app.emit(
                    "chat://error",
                    serde_json::json!({ "request_id": req.request_id, "message": error }),
                );
            } else {
                let outcome = ChatOutcome {
                    message_id: assistant.id,
                    content: result.content,
                    meta: result.meta,
                };
                let _ = app.emit(
                    "chat://done",
                    serde_json::json!({ "request_id": req.request_id, "outcome": outcome }),
                );
            }
        }
        Err(error) => {
            let message = error.to_string();
            let meta = MessageMeta {
                mode: Some(req.mode.clone()),
                error: Some(message.clone()),
                ..Default::default()
            };
            let _ = db.add_message(&session.id, "assistant", "", Some(&meta));
            let _ = db.touch_session(&session.id, None, &req.mode);
            let _ = app.emit(
                "chat://error",
                serde_json::json!({ "request_id": req.request_id, "message": message }),
            );
        }
    }
    Ok(())
}

fn title_for(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > 64 {
        flat.chars().take(64).collect::<String>() + "…"
    } else if flat.is_empty() {
        "Новый запрос".into()
    } else {
        flat
    }
}

#[tauri::command]
pub async fn search_now(
    state: State<'_, AppState>,
    query: String,
    count: u32,
) -> Result<pulsar_core::SearchResponse, String> {
    let count = count.clamp(1, 30) as usize;
    let db_path = state.paths.db_path.clone();
    let queries = vec![query];
    let key = cache_key(&queries, count);
    let db = Database::open(&db_path).map_err(|error| error.to_string())?;
    if let Some(raw) = db
        .cache_get(&key, 15 * 60 * 1000)
        .map_err(|error| error.to_string())?
    {
        if let Ok(response) = serde_json::from_str::<pulsar_core::SearchResponse>(&raw) {
            return Ok(response);
        }
    }
    let engine = SearchEngine::new().map_err(|error| error.to_string())?;
    let response = engine.search(&queries, count).await;
    if let Ok(raw) = serde_json::to_string(&response) {
        let _ = db.cache_put(&key, &raw);
    }
    Ok(response)
}

#[tauri::command]
pub fn library_search(
    state: State<'_, AppState>,
    query: String,
    limit: u32,
) -> Result<Vec<LibraryPage>, String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    db.library_search(&query, limit.clamp(1, 200) as usize)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn library_stats(state: State<'_, AppState>) -> Result<LibraryStats, String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    db.library_stats().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn clear_data(state: State<'_, AppState>, what: String) -> Result<(), String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    match what.as_str() {
        "cache" => db.clear_cache().map_err(|error| error.to_string()),
        "index" => db.clear_index().map_err(|error| error.to_string()),
        "history" => db.clear_history().map_err(|error| error.to_string()),
        other => Err(format!("Неизвестный тип данных: {other}")),
    }
}

#[tauri::command]
pub fn export_session(state: State<'_, AppState>, session_id: String) -> Result<String, String> {
    let db = Database::open(&state.paths.db_path).map_err(|error| error.to_string())?;
    db.export_session(&session_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    let parsed = url::Url::parse(&url).map_err(|_| "Некорректная ссылка".to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("Разрешены только http/https ссылки".into());
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn reveal_data(state: State<'_, AppState>) -> Result<(), String> {
    Command::new("explorer")
        .arg(&state.paths.data_dir)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn benchmark(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let status = state.engine.status();
    if status.state != "ready" {
        return Err("Движок не готов".into());
    }
    let engine = EngineClient::new(status.port.unwrap_or(8099));
    let sample = "Пульсар — локальная исследовательская станция. Она запускает языковую модель на видеокарте, \
                  ищет источники в открытом вебе и отвечает с цитатами. Проверка скорости измеряет, как быстро \
                  модель обрабатывает контекст и генерирует токены на этой машине. ".repeat(6);
    let messages = vec![
        ChatTurn::system("Отвечай предельно кратко."),
        ChatTurn::user(format!("{sample}\n\nСкажи одно слово: работает.")),
    ];
    let params = GenParams {
        temperature: 0.0,
        top_p: 1.0,
        max_tokens: 32,
    };
    let started = Instant::now();
    let cancel = AtomicBool::new(false);
    let mut streamed = String::new();
    let result = engine
        .stream(&messages, &params, &cancel, |delta| {
            streamed.push_str(delta)
        })
        .await
        .map_err(|error| error.to_string())?;
    let elapsed = started.elapsed().as_secs_f64().max(0.001);
    let tokens = result
        .completion_tokens
        .unwrap_or_else(|| (streamed.chars().count() as f64 / 3.6).max(1.0) as u64)
        as f64;
    let tps = result.tokens_per_second.unwrap_or_else(|| tokens / elapsed);
    let prompt_tps = result.prompt_tokens_per_second.unwrap_or(0.0);
    Ok(serde_json::json!({
        "tokens_per_second": tps,
        "prompt_per_second": prompt_tps,
        "time_to_first_token_ms": result.time_to_first_token_ms.unwrap_or(0),
        "prompt_tokens": result.prompt_tokens.unwrap_or(0),
        "completion_tokens": result.completion_tokens.unwrap_or(0),
        "elapsed_ms": (elapsed * 1000.0) as u64,
        "sample": result.content.chars().take(80).collect::<String>(),
    }))
}

fn webview2_version() -> Option<String> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;
    const GUID: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let paths = [
        (
            HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{GUID}"),
        ),
        (
            HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{GUID}"),
        ),
        (
            HKEY_CURRENT_USER,
            format!(r"Software\Microsoft\EdgeUpdate\Clients\{GUID}"),
        ),
    ];
    for (hive, path) in paths {
        if let Ok(key) = RegKey::predef(hive).open_subkey(&path) {
            if let Ok(version) = key.get_value::<String, _>("pv") {
                if !version.trim().is_empty() {
                    return Some(version);
                }
            }
        }
    }
    None
}

fn os_version() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
    else {
        return std::env::consts::OS.to_string();
    };
    let product: String = key.get_value("ProductName").unwrap_or_default();
    let build: String = key.get_value("CurrentBuild").unwrap_or_default();
    let display = key
        .get_value::<String, _>("DisplayVersion")
        .unwrap_or_default();
    let mut parts = vec![product.trim().to_string()];
    if !display.trim().is_empty() {
        parts.push(display);
    }
    if !build.trim().is_empty() {
        parts.push(build);
    }
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
