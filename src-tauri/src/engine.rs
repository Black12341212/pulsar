use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use pulsar_brain::EngineClient;
use pulsar_core::{model_label, AppPaths, Settings};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct EngineStatus {
    pub state: String,
    pub port: Option<u16>,
    pub model: Option<String>,
    pub model_path: Option<String>,
    pub gpu: Option<String>,
    pub vram_mb: Option<u64>,
    pub ngl: Option<u32>,
    pub ctx: Option<u32>,
    pub message: Option<String>,
}

impl Default for EngineStatus {
    fn default() -> Self {
        Self {
            state: "stopped".into(),
            port: None,
            model: None,
            model_path: None,
            gpu: None,
            vram_mb: None,
            ngl: None,
            ctx: None,
            message: None,
        }
    }
}

pub struct EngineManager {
    status: RwLock<EngineStatus>,
    child: Mutex<Option<Child>>,
    adopted: AtomicBool,
    busy: AtomicBool,
}

impl EngineManager {
    pub fn new() -> Self {
        Self {
            status: RwLock::new(EngineStatus::default()),
            child: Mutex::new(None),
            adopted: AtomicBool::new(false),
            busy: AtomicBool::new(false),
        }
    }

    pub fn status(&self) -> EngineStatus {
        self.status
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    fn set_status(&self, app: &AppHandle, status: EngineStatus) {
        if let Ok(mut guard) = self.status.write() {
            *guard = status.clone();
        }
        let _ = app.emit("engine://status", status);
    }

    pub async fn start(
        self: &Arc<Self>,
        app: AppHandle,
        paths: AppPaths,
        settings: Settings,
    ) -> EngineStatus {
        let current = self.status();
        if current.state == "ready" || current.state == "starting" {
            return current;
        }
        if self.busy.swap(true, Ordering::SeqCst) {
            return self.status();
        }
        let result = self.start_inner(&app, &paths, &settings).await;
        self.busy.store(false, Ordering::SeqCst);
        result
    }

    async fn start_inner(
        self: &Arc<Self>,
        app: &AppHandle,
        paths: &AppPaths,
        settings: &Settings,
    ) -> EngineStatus {
        let port = settings.engine_port;
        let client = EngineClient::new(port);
        let Some(model_path) = settings
            .model_path
            .clone()
            .filter(|path| !path.trim().is_empty())
            .or_else(|| pulsar_core::settings::first_model(paths))
        else {
            let status = EngineStatus {
                state: "error".into(),
                port: Some(port),
                message: Some("Модель .gguf не найдена в llm\\models".into()),
                ..Default::default()
            };
            self.set_status(app, status.clone());
            return status;
        };

        let label = model_label(&model_path);
        let gpu_info = detect_gpu(paths, &model_path);
        let model_bytes = std::fs::metadata(&model_path)
            .map(|meta| meta.len())
            .unwrap_or(0);
        let block_count = gguf_block_count(&model_path).unwrap_or(36);
        let ngl = if settings.auto_gpu {
            auto_layers(
                &gpu_info,
                model_bytes,
                block_count,
                settings.ctx_size,
                settings.kv_cache_quant,
            )
        } else {
            settings.gpu_layers.unwrap_or(24).min(999)
        };
        let gpu = gpu_info.name.clone();
        let vram_mb = gpu_info.total_mb;

        if client.health().await {
            self.adopted.store(true, Ordering::SeqCst);
            let status = EngineStatus {
                state: "ready".into(),
                port: Some(port),
                model: Some(label),
                model_path: Some(model_path),
                gpu,
                vram_mb,
                ngl: Some(ngl),
                ctx: Some(settings.ctx_size),
                message: Some("используется уже запущенный движок".into()),
            };
            self.set_status(app, status.clone());
            return status;
        }

        let log_path = paths.logs_dir.join("engine.log");
        let _ = std::fs::remove_file(&log_path);

        let starting = match self.spawn_process(
            app,
            paths,
            settings,
            &model_path,
            ngl,
            gpu.clone(),
            vram_mb,
        ) {
            Ok(status) => status,
            Err(status) => return status,
        };

        let manager = self.clone();
        let app_handle = app.clone();
        let paths_clone = paths.clone();
        let settings_clone = settings.clone();
        let model_path_clone = model_path.clone();
        let log_path_clone = log_path.clone();
        let ctx = settings.ctx_size;
        let auto_gpu = settings.auto_gpu;
        tauri::async_runtime::spawn(async move {
            let client = EngineClient::new(port);
            let mut ngl = ngl;
            let mut attempts = 1u32;
            loop {
                let deadline = Instant::now() + Duration::from_secs(240);
                loop {
                    if client.health().await {
                        let mut status = manager.status();
                        status.state = "ready".into();
                        status.message = None;
                        status.ngl = Some(ngl);
                        status.ctx = Some(ctx);
                        manager.set_status(&app_handle, status);
                        return;
                    }
                    if manager.status().state == "stopped" {
                        return;
                    }
                    let exited = manager
                        .child
                        .lock()
                        .ok()
                        .and_then(|mut guard| {
                            guard
                                .as_mut()
                                .and_then(|child| child.try_wait().ok().flatten())
                        })
                        .map(|status| format!("{status}"));
                    if let Some(exit) = exited {
                        let oom =
                            auto_gpu && attempts < 3 && ngl > 0 && log_looks_oom(&log_path_clone);
                        if oom {
                            ngl = next_layers(ngl, block_count);
                            attempts += 1;
                            let mut status = manager.status();
                            status.state = "starting".into();
                            status.ngl = Some(ngl);
                            status.message = Some(format!(
                                "Не хватило видеопамяти ({exit}). Пробую {ngl} слоёв…"
                            ));
                            manager.set_status(&app_handle, status);
                            tokio::time::sleep(Duration::from_millis(500)).await;
                            if let Err(status) = manager.spawn_process(
                                &app_handle,
                                &paths_clone,
                                &settings_clone,
                                &model_path_clone,
                                ngl,
                                gpu.clone(),
                                vram_mb,
                            ) {
                                manager.set_status(&app_handle, status);
                                return;
                            }
                            continue;
                        }
                        let mut status = manager.status();
                        status.state = "error".into();
                        status.message = Some(format!(
                            "Движок завершился ({exit}). Подробности: data\\logs\\engine.log"
                        ));
                        manager.set_status(&app_handle, status);
                        return;
                    }
                    if Instant::now() > deadline {
                        let mut status = manager.status();
                        status.state = "error".into();
                        status.message = Some("Движок не ответил за 240 секунд".into());
                        manager.set_status(&app_handle, status);
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
        });

        starting
    }

    fn spawn_process(
        &self,
        app: &AppHandle,
        paths: &AppPaths,
        settings: &Settings,
        model_path: &str,
        ngl: u32,
        gpu: Option<String>,
        vram_mb: Option<u64>,
    ) -> Result<EngineStatus, EngineStatus> {
        let port = settings.engine_port;
        let exe = paths.engine_dir.join("llama-server.exe");
        if !exe.is_file() {
            let status = EngineStatus {
                state: "error".into(),
                port: Some(port),
                model: Some(model_label(model_path)),
                model_path: Some(model_path.to_string()),
                gpu,
                vram_mb,
                ngl: Some(ngl),
                ctx: Some(settings.ctx_size),
                message: Some(format!("Не найден {}", exe.display())),
            };
            self.set_status(app, status.clone());
            return Err(status);
        }

        let log_path = paths.logs_dir.join("engine.log");
        let log = match OpenOptions::new().create(true).append(true).open(&log_path) {
            Ok(file) => file,
            Err(error) => {
                let status = EngineStatus {
                    state: "error".into(),
                    message: Some(format!("Не удалось открыть лог движка: {error}")),
                    ..Default::default()
                };
                self.set_status(app, status.clone());
                return Err(status);
            }
        };
        let log_err = log.try_clone().ok();

        let mut command = Command::new(&exe);
        command
            .current_dir(&paths.tmp_dir)
            .arg("-m")
            .arg(model_path)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("-c")
            .arg(settings.ctx_size.to_string())
            .arg("-ngl")
            .arg(ngl.to_string())
            .arg("-t")
            .arg(settings.engine_threads.to_string())
            .arg("-tb")
            .arg(settings.engine_threads.to_string())
            .arg("-np")
            .arg("1")
            .arg("--cache-reuse")
            .arg("256")
            .arg("--no-webui")
            .arg("--jinja");
        let lora_path = paths
            .root
            .join("llm")
            .join("loras")
            .join("pulsar-lora.gguf");
        if lora_path.is_file() {
            command.arg("--lora").arg(&lora_path);
        }
        command.stdin(Stdio::null()).stdout(Stdio::from(log));
        if settings.kv_cache_quant {
            command.args(["-ctk", "q8_0", "-ctv", "q8_0"]);
        }
        if settings.flash_attention {
            command.args(["-fa", "on"]);
        }
        if let Some(err) = log_err {
            command.stderr(Stdio::from(err));
        }
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);

        match command.spawn() {
            Ok(child) => {
                if let Ok(mut guard) = self.child.lock() {
                    *guard = Some(child);
                }
                let status = EngineStatus {
                    state: "starting".into(),
                    port: Some(port),
                    model: Some(model_label(model_path)),
                    model_path: Some(model_path.to_string()),
                    gpu,
                    vram_mb,
                    ngl: Some(ngl),
                    ctx: Some(settings.ctx_size),
                    message: Some("загрузка модели…".into()),
                };
                self.set_status(app, status.clone());
                Ok(status)
            }
            Err(error) => {
                let status = EngineStatus {
                    state: "error".into(),
                    port: Some(port),
                    model: Some(model_label(model_path)),
                    model_path: Some(model_path.to_string()),
                    gpu,
                    vram_mb,
                    ngl: Some(ngl),
                    ctx: Some(settings.ctx_size),
                    message: Some(format!("Не удалось запустить движок: {error}")),
                };
                self.set_status(app, status.clone());
                Err(status)
            }
        }
    }

    fn kill_child(&self) -> bool {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
                return true;
            }
        }
        false
    }

    /// Stops only an engine started by this process. An adopted external
    /// server is left untouched.
    pub fn shutdown(&self) {
        self.kill_child();
    }

    pub async fn stop(&self, app: &AppHandle) -> EngineStatus {
        let had_child = self.kill_child();
        let adopted = self.adopted.swap(false, Ordering::SeqCst);
        let mut status = self.status();
        status.state = "stopped".into();
        status.message = if !had_child && adopted {
            Some("внешний движок на порту продолжает работать".into())
        } else {
            None
        };
        self.set_status(app, status.clone());
        status
    }

    pub async fn restart(
        self: &Arc<Self>,
        app: AppHandle,
        paths: AppPaths,
        settings: Settings,
    ) -> EngineStatus {
        self.stop(&app).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        self.start(app, paths, settings).await
    }
}

pub const SCOUT_PORT: u16 = 8100;

/// Optional tiny planner engine. Runs next to the main model and never
/// blocks the app: without a Scout GGUF the pipeline falls back to Qwen.
pub struct ScoutManager {
    status: RwLock<EngineStatus>,
    child: Mutex<Option<Child>>,
    adopted: AtomicBool,
    busy: AtomicBool,
}

impl ScoutManager {
    pub fn new() -> Self {
        Self {
            status: RwLock::new(EngineStatus::default()),
            child: Mutex::new(None),
            adopted: AtomicBool::new(false),
            busy: AtomicBool::new(false),
        }
    }

    pub fn status(&self) -> EngineStatus {
        self.status
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    fn set_status(&self, app: &AppHandle, status: EngineStatus) {
        if let Ok(mut guard) = self.status.write() {
            *guard = status.clone();
        }
        let _ = app.emit("scout://status", status);
    }

    pub fn port_if_ready(&self) -> Option<u16> {
        let status = self.status();
        if status.state == "ready" {
            status.port
        } else {
            None
        }
    }

    pub async fn start(
        self: &Arc<Self>,
        app: AppHandle,
        paths: AppPaths,
        settings: Settings,
    ) -> EngineStatus {
        let current = self.status();
        if current.state == "ready" || current.state == "starting" {
            return current;
        }
        if self.busy.swap(true, Ordering::SeqCst) {
            return self.status();
        }
        let result = self.start_inner(&app, &paths, &settings).await;
        self.busy.store(false, Ordering::SeqCst);
        result
    }

    async fn start_inner(
        self: &Arc<Self>,
        app: &AppHandle,
        paths: &AppPaths,
        settings: &Settings,
    ) -> EngineStatus {
        let port = if settings.engine_port == SCOUT_PORT {
            SCOUT_PORT + 1
        } else {
            SCOUT_PORT
        };
        let model_path = paths
            .root
            .join("llm")
            .join("scout")
            .join("pulsar-scout.gguf");
        if !model_path.is_file() {
            let status = EngineStatus {
                state: "stopped".into(),
                port: Some(port),
                message: Some("Pulsar-Scout не установлен".into()),
                ..Default::default()
            };
            self.set_status(app, status.clone());
            return status;
        }

        let label = "Pulsar-Scout".to_string();
        let client = EngineClient::new(port);
        if client.health().await {
            self.adopted.store(true, Ordering::SeqCst);
            let status = EngineStatus {
                state: "ready".into(),
                port: Some(port),
                model: Some(label),
                model_path: Some(model_path.display().to_string()),
                ngl: Some(0),
                ctx: Some(512),
                message: Some("используется уже запущенный Scout".into()),
                ..Default::default()
            };
            self.set_status(app, status.clone());
            return status;
        }

        let exe = paths.engine_dir.join("llama-server.exe");
        if !exe.is_file() {
            let status = EngineStatus {
                state: "error".into(),
                port: Some(port),
                model: Some(label),
                model_path: Some(model_path.display().to_string()),
                message: Some(format!("Не найден {}", exe.display())),
                ..Default::default()
            };
            self.set_status(app, status.clone());
            return status;
        }

        let log_path = paths.logs_dir.join("scout.log");
        let log = match std::fs::File::create(&log_path) {
            Ok(file) => file,
            Err(error) => {
                let status = EngineStatus {
                    state: "error".into(),
                    message: Some(format!("Не удалось открыть лог Scout: {error}")),
                    ..Default::default()
                };
                self.set_status(app, status.clone());
                return status;
            }
        };
        let log_err = log.try_clone().ok();
        let threads = settings.engine_threads.clamp(1, 4);

        let mut command = Command::new(&exe);
        command
            .current_dir(&paths.tmp_dir)
            .arg("-m")
            .arg(&model_path)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("-c")
            .arg("512")
            .arg("-ngl")
            .arg("0")
            .arg("-t")
            .arg(threads.to_string())
            .arg("--no-webui")
            .stdin(Stdio::null())
            .stdout(Stdio::from(log));
        if let Some(err) = log_err {
            command.stderr(Stdio::from(err));
        }
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);

        match command.spawn() {
            Ok(child) => {
                if let Ok(mut guard) = self.child.lock() {
                    *guard = Some(child);
                }
            }
            Err(error) => {
                let status = EngineStatus {
                    state: "error".into(),
                    port: Some(port),
                    model: Some(label),
                    model_path: Some(model_path.display().to_string()),
                    message: Some(format!("Не удалось запустить Scout: {error}")),
                    ..Default::default()
                };
                self.set_status(app, status.clone());
                return status;
            }
        }

        let starting = EngineStatus {
            state: "starting".into(),
            port: Some(port),
            model: Some(label),
            model_path: Some(model_path.display().to_string()),
            ngl: Some(0),
            ctx: Some(512),
            message: Some("загрузка планировщика…".into()),
            ..Default::default()
        };
        self.set_status(app, starting.clone());

        let manager = self.clone();
        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let client = EngineClient::new(port);
            let deadline = Instant::now() + Duration::from_secs(60);
            loop {
                if client.health().await {
                    let mut status = manager.status();
                    status.state = "ready".into();
                    status.message = None;
                    manager.set_status(&app_handle, status);
                    return;
                }
                let exited = manager
                    .child
                    .lock()
                    .ok()
                    .and_then(|mut guard| {
                        guard
                            .as_mut()
                            .and_then(|child| child.try_wait().ok().flatten())
                    })
                    .map(|status| format!("{status}"));
                if let Some(exit) = exited {
                    let mut status = manager.status();
                    status.state = "error".into();
                    status.message = Some(format!(
                        "Scout завершился ({exit}). Подробности: data\\logs\\scout.log"
                    ));
                    manager.set_status(&app_handle, status);
                    return;
                }
                if Instant::now() > deadline {
                    let mut status = manager.status();
                    status.state = "error".into();
                    status.message = Some("Scout не ответил за 60 секунд".into());
                    manager.set_status(&app_handle, status);
                    return;
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        });

        starting
    }

    fn kill_child(&self) -> bool {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
                return true;
            }
        }
        false
    }

    pub fn shutdown(&self) {
        self.kill_child();
    }

    pub async fn stop(&self, app: &AppHandle) -> EngineStatus {
        let had_child = self.kill_child();
        let adopted = self.adopted.swap(false, Ordering::SeqCst);
        let mut status = self.status();
        status.state = "stopped".into();
        status.message = if !had_child && adopted {
            Some("внешний Scout на порту продолжает работать".into())
        } else {
            None
        };
        self.set_status(app, status.clone());
        status
    }
}

#[derive(Clone, Debug, Default)]
struct GpuInfo {
    name: Option<String>,
    total_mb: Option<u64>,
    free_mb: Option<u64>,
}

const MIB: u64 = 1024 * 1024;
const GPU_RESERVE_MB: u64 = 160;
const GPU_COMPUTE_MB: u64 = 400;

/// Asks llama.cpp itself which Vulkan devices it can use. This works for
/// NVIDIA, AMD and Intel alike, and reports current free VRAM. Falls back to
/// nvidia-smi when the device listing is unavailable.
fn detect_gpu(paths: &AppPaths, _model_path: &str) -> GpuInfo {
    if let Some(info) = gpu_from_list_devices(paths) {
        return info;
    }
    gpu_from_nvidia_smi().unwrap_or_default()
}

fn gpu_from_list_devices(paths: &AppPaths) -> Option<GpuInfo> {
    let exe = paths.engine_dir.join("llama-server.exe");
    if !exe.is_file() {
        return None;
    }
    let mut command = Command::new(&exe);
    command
        .arg("--list-devices")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let output = command.output().ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    parse_devices(&text)
}

fn parse_devices(text: &str) -> Option<GpuInfo> {
    let mut best: Option<GpuInfo> = None;
    for line in text.lines() {
        let line = line.trim();
        let lower = line.to_ascii_lowercase();
        if !lower.starts_with("vulkan") && !lower.starts_with("cuda") {
            continue;
        }
        let Some(colon) = line.find(':') else {
            continue;
        };
        let rest = line[colon + 1..].trim();
        let Some(open) = rest.rfind('(') else {
            continue;
        };
        let name = rest[..open].trim();
        if name.is_empty() {
            continue;
        }
        let tail = rest[open + 1..].trim_end_matches(')');
        let mut total = None;
        let mut free = None;
        for part in tail.split(',') {
            let part = part.trim();
            if part.contains("free") {
                free = first_number(part);
            } else {
                total = first_number(part);
            }
        }
        let Some(total_mb) = total else {
            continue;
        };
        let info = GpuInfo {
            name: Some(name.to_string()),
            total_mb: Some(total_mb),
            free_mb: free.or(Some(total_mb)),
        };
        let better = best
            .as_ref()
            .map(|current| info.free_mb.unwrap_or(0) > current.free_mb.unwrap_or(0))
            .unwrap_or(true);
        if better {
            best = Some(info);
        }
    }
    best
}

fn gpu_from_nvidia_smi() -> Option<GpuInfo> {
    let mut command = Command::new("nvidia-smi");
    command
        .args([
            "--query-gpu=name,memory.total,memory.free",
            "--format=csv,noheader,nounits",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next()?;
    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    let name = parts
        .first()
        .filter(|part| !part.is_empty())
        .map(|part| part.to_string());
    let number = |index: usize| parts.get(index).and_then(|part| part.parse::<u64>().ok());
    let total = number(1);
    let free = number(2).or(total);
    Some(GpuInfo {
        name,
        total_mb: total,
        free_mb: free,
    })
}

fn first_number(text: &str) -> Option<u64> {
    let mut digits = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            break;
        }
    }
    digits.parse().ok()
}

/// Returns 99 for a full offload, 0 when no usable GPU is present, otherwise
/// the number of transformer layers that fit into the free VRAM.
fn auto_layers(
    info: &GpuInfo,
    model_bytes: u64,
    block_count: u32,
    ctx: u32,
    kv_quant: bool,
) -> u32 {
    let Some(total_mb) = info.total_mb else {
        return 0;
    };
    if total_mb == 0 || model_bytes == 0 || block_count == 0 {
        return 0;
    }
    let model_mb = (model_bytes + MIB - 1) / MIB;
    let free_mb = info.free_mb.unwrap_or(total_mb).min(total_mb);
    if free_mb < 512 {
        return 0;
    }
    let kv_per_8k = if kv_quant { 160 } else { 320 };
    let kv_mb = (ctx.max(512) as u64 * kv_per_8k + 8191) / 8192;
    let full_need = model_mb + kv_mb + GPU_COMPUTE_MB + GPU_RESERVE_MB;
    if free_mb >= full_need {
        return 99;
    }
    let budget = free_mb.saturating_sub(GPU_COMPUTE_MB + GPU_RESERVE_MB + kv_mb / 2);
    let fit = budget.saturating_mul(block_count as u64) / model_mb.max(1);
    let cap = block_count.saturating_sub(2);
    fit.min(cap as u64) as u32
}

/// Drops four layers at a time, keeping a usable floor. A full offload (99)
/// first becomes `block_count - 4`, which is usually the next safe step.
fn next_layers(ngl: u32, block_count: u32) -> u32 {
    let blocks = block_count.max(1);
    if ngl >= blocks || ngl >= 99 {
        blocks.saturating_sub(4).max(1)
    } else {
        ngl.saturating_sub(4)
    }
}

fn log_looks_oom(path: &std::path::Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let start = len.saturating_sub(128 * 1024);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return false;
    }
    let mut text = String::new();
    let _ = file.take(128 * 1024).read_to_string(&mut text);
    let text = text.to_ascii_lowercase();
    [
        "out of memory",
        "outofdevicememory",
        "out_of_device_memory",
        "failed to allocate",
        "alloc_tensor_range",
        "unable to allocate",
        "device memory",
        "vk_error",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

/// Reads the layer count from the GGUF metadata. Used to size partial GPU
/// offloads precisely instead of assuming a fixed architecture.
fn gguf_block_count(path: &str) -> Option<u32> {
    let mut file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).ok()?;
    if &magic != b"GGUF" {
        return None;
    }
    let version = read_u32(&mut file)?;
    if version < 2 {
        return None;
    }
    let _tensor_count = read_u64(&mut file)?;
    let kv_count = read_u64(&mut file)?;
    if kv_count > 100_000 {
        return None;
    }
    let mut arch: Option<String> = None;
    let mut blocks: Vec<(String, u32)> = Vec::new();
    for _ in 0..kv_count {
        let key = read_string(&mut file)?;
        let ty = read_u32(&mut file)?;
        if key == "general.architecture" && ty == 8 {
            arch = read_string(&mut file);
        } else if key.ends_with(".block_count") {
            let value = match ty {
                4 | 5 => read_u32(&mut file).map(u64::from),
                10 | 11 => read_u64(&mut file),
                _ => {
                    skip_value(&mut file, ty);
                    None
                }
            };
            if let Some(value) = value {
                blocks.push((key, value as u32));
            }
        } else if skip_value(&mut file, ty).is_none() {
            return None;
        }
    }
    if let Some(arch) = arch {
        if let Some((_, value)) = blocks
            .iter()
            .find(|(key, _)| key.strip_suffix(".block_count") == Some(arch.as_str()))
        {
            return Some(*value).filter(|value| *value > 0);
        }
    }
    blocks
        .first()
        .map(|(_, value)| *value)
        .filter(|value| *value > 0)
}

fn read_u32<R: Read>(reader: &mut R) -> Option<u32> {
    let mut buf = [0u8; 4];
    reader.read_exact(&mut buf).ok()?;
    Some(u32::from_le_bytes(buf))
}

fn read_u64<R: Read>(reader: &mut R) -> Option<u64> {
    let mut buf = [0u8; 8];
    reader.read_exact(&mut buf).ok()?;
    Some(u64::from_le_bytes(buf))
}

fn read_string<R: Read>(reader: &mut R) -> Option<String> {
    let len = read_u64(reader)?;
    if len > 16 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    reader.read_exact(&mut buf).ok()?;
    String::from_utf8(buf).ok()
}

fn skip_bytes<R: Read>(reader: &mut R, len: u64) -> Option<()> {
    std::io::copy(&mut reader.take(len), &mut std::io::sink()).ok()?;
    Some(())
}

fn skip_value<R: Read>(reader: &mut R, ty: u32) -> Option<()> {
    match ty {
        0 | 1 | 7 => skip_bytes(reader, 1),
        2 | 3 => skip_bytes(reader, 2),
        4 | 5 | 6 => skip_bytes(reader, 4),
        8 => {
            let len = read_u64(reader)?;
            skip_bytes(reader, len)
        }
        9 => {
            let elem = read_u32(reader)?;
            let len = read_u64(reader)?;
            if len > 10_000_000 {
                return None;
            }
            for _ in 0..len {
                skip_value(reader, elem)?;
            }
            Some(())
        }
        10 | 11 | 12 => skip_bytes(reader, 8),
        _ => None,
    }
}
