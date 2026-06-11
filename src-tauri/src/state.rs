use crate::config::{load_config, DogsledConfig};
use crate::files::FileService;
use crate::models::ModelPreset;
use crate::pty::PtyManager;
use crate::session::SessionManager;
use crate::snapshot::ShadowGitStore;
use parking_lot::Mutex;
use std::sync::Arc;

pub struct AppState {
    pub config: DogsledConfig,
    pub sessions: SessionManager,
    pub pty: PtyManager,
    pub files: Mutex<FileService>,
    pub snapshots: Mutex<Option<ShadowGitStore>>,
    pub ignore_patterns: Vec<String>,
}

impl AppState {
    pub fn new() -> anyhow::Result<Arc<Self>> {
        let config = load_config();
        let ignore = std::fs::read_to_string(".dogsledignore")
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| l.to_string())
            .collect();
        Ok(Arc::new(Self {
            sessions: SessionManager::new()?,
            pty: PtyManager::new(config.clone()),
            files: Mutex::new(FileService::new(config.files.debounce_ms)),
            snapshots: Mutex::new(None),
            config,
            ignore_patterns: ignore,
        }))
    }

    pub fn model_presets(config: &DogsledConfig) -> Vec<ModelPreset> {
        config
            .models
            .iter()
            .map(|m| ModelPreset {
                id: m.id.clone(),
                label: m.label.clone(),
                model: m.model.clone(),
                agent: "code-puppy".into(),
            })
            .collect()
    }
}
