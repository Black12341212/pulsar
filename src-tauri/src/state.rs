use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};

use pulsar_core::{AppPaths, Settings};

use crate::engine::{EngineManager, ScoutManager};

#[derive(Clone)]
pub struct AppState {
    pub paths: AppPaths,
    pub settings: Arc<RwLock<Settings>>,
    pub engine: Arc<EngineManager>,
    pub scout: Arc<ScoutManager>,
    pub cancels: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
}

impl AppState {
    pub fn new(paths: AppPaths, settings: Settings) -> Self {
        Self {
            paths,
            settings: Arc::new(RwLock::new(settings)),
            engine: Arc::new(EngineManager::new()),
            scout: Arc::new(ScoutManager::new()),
            cancels: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
