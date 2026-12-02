pub mod db;
pub mod paths;
pub mod settings;
pub mod types;

pub use db::{Database, PageRecord};
pub use paths::AppPaths;
pub use settings::{first_model, load_settings, model_label, save_settings, Settings};
pub use types::*;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
