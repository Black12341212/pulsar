use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub root: PathBuf,
    pub data_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub tmp_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub webview_dir: PathBuf,
    pub engine_dir: PathBuf,
    pub models_dir: PathBuf,
    pub db_path: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let root = resolve_root();
        let data_dir = root.join("data");
        Self {
            logs_dir: data_dir.join("logs"),
            tmp_dir: data_dir.join("tmp"),
            cache_dir: data_dir.join("cache"),
            webview_dir: data_dir.join("webview"),
            db_path: data_dir.join("pulsar.db"),
            engine_dir: root.join("engine"),
            models_dir: root.join("llm").join("models"),
            data_dir,
            root,
        }
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        for dir in [
            &self.data_dir,
            &self.logs_dir,
            &self.tmp_dir,
            &self.cache_dir,
            &self.webview_dir,
            &self.models_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }
}

fn resolve_root() -> PathBuf {
    if let Ok(value) = std::env::var("PULSAR_ROOT") {
        let path = PathBuf::from(value);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }

    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let start = exe
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    for dir in start.ancestors() {
        if dir.join("engine").join("llama-server.exe").is_file()
            && dir.join("llm").join("models").is_dir()
        {
            return dir.to_path_buf();
        }
    }

    for dir in start.ancestors() {
        if dir.join("package.json").is_file() && dir.join("src-tauri").is_dir() {
            return dir.to_path_buf();
        }
    }

    std::env::current_dir().unwrap_or(start)
}
