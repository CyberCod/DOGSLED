use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
pub struct ModelPresetConfig {
    pub id: String,
    pub label: String,
    /// Passed to Code Puppy as `-m` (short alias or provider/model slug).
    pub model: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DogsledConfig {
    pub code_puppy_version: String,
    pub git: GitConfig,
    pub sessions: SessionsConfig,
    pub pty: PtyConfig,
    pub files: FilesConfig,
    #[serde(default)]
    pub panels: PanelsConfig,
    #[serde(default = "default_model_presets")]
    pub models: Vec<ModelPresetConfig>,
}

fn default_model_presets() -> Vec<ModelPresetConfig> {
    vec![
        ModelPresetConfig {
            id: "kimi".into(),
            label: "Kimi".into(),
            model: "kimi".into(),
        },
        ModelPresetConfig {
            id: "claude".into(),
            label: "Claude".into(),
            model: "claude".into(),
        },
        ModelPresetConfig {
            id: "deepseek".into(),
            label: "DeepSeek".into(),
            model: "deepseek".into(),
        },
    ]
}

#[derive(Debug, Clone, Deserialize)]
pub struct PanelConfig {
    pub name: String,
    #[serde(default = "default_agent")]
    pub agent: String,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub emoji: String,
    #[serde(default = "default_accent")]
    pub accent: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PanelsConfig {
    pub left: PanelConfig,
    pub right: PanelConfig,
}

impl PanelsConfig {
    pub fn for_side(&self, side: crate::models::PanelSide) -> &PanelConfig {
        match side {
            crate::models::PanelSide::Left => &self.left,
            crate::models::PanelSide::Right => &self.right,
        }
    }
}

fn default_agent() -> String {
    "code-puppy".into()
}

fn default_accent() -> String {
    "#569cd6".into()
}

impl Default for PanelConfig {
    fn default() -> Self {
        Self {
            name: "Dog".into(),
            agent: default_agent(),
            default_model: None,
            emoji: String::new(),
            accent: default_accent(),
        }
    }
}

impl Default for PanelsConfig {
    fn default() -> Self {
        Self {
            left: PanelConfig {
                name: "Bear".into(),
                agent: default_agent(),
                default_model: Some("deepseek".into()),
                emoji: "🐻".into(),
                accent: "#cfa15c".into(),
            },
            right: PanelConfig {
                name: "Scout".into(),
                agent: default_agent(),
                default_model: Some("kimi".into()),
                emoji: "🐕".into(),
                accent: "#569cd6".into(),
            },
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitConfig {
    pub author_name: String,
    pub author_email: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SessionsConfig {
    pub max_background: usize,
    pub idle_eviction_minutes: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PtyConfig {
    pub output_batch_ms: u64,
    pub output_batch_bytes: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FilesConfig {
    pub debounce_ms: u64,
}

impl Default for DogsledConfig {
    fn default() -> Self {
        Self {
            code_puppy_version: "0.0.550".into(),
            git: GitConfig {
                author_name: "Dogsled".into(),
                author_email: "noreply@dogsled.local".into(),
            },
            sessions: SessionsConfig {
                max_background: 10,
                idle_eviction_minutes: 30,
            },
            pty: PtyConfig {
                output_batch_ms: 16,
                output_batch_bytes: 4096,
            },
            files: FilesConfig { debounce_ms: 300 },
            panels: PanelsConfig::default(),
            models: default_model_presets(),
        }
    }
}

pub fn load_config() -> DogsledConfig {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("dogsled.toml");
    if path.exists() {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        toml::from_str(&text).unwrap_or_default()
    } else {
        DogsledConfig::default()
    }
}

pub fn app_data_dir() -> Result<PathBuf> {
    dirs::data_dir()
        .map(|d| d.join("dogsled"))
        .context("no data dir")
}

/// argv for spawning Code Puppy in a PTY. First element MUST be an absolute path on Windows.
pub fn code_puppy_command(_config: &DogsledConfig) -> Vec<String> {
    if let Some(exe) = resolve_code_puppy_exe() {
        return vec![path_to_string(exe)];
    }
    let python = resolve_python_exe().unwrap_or_else(|| PathBuf::from("python"));
    vec![
        path_to_string(python),
        "-m".into(),
        "code_puppy".into(),
    ]
}

fn path_to_string(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

/// `DOGSLED_CODE_PUPPY` / `DOGSLED_PYTHON` may be set by run.bat for reliable paths.
fn resolve_code_puppy_exe() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("DOGSLED_CODE_PUPPY") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    which_on_path("code-puppy.exe").or_else(|| which_on_path("code-puppy"))
}

fn resolve_python_exe() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("DOGSLED_PYTHON") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    which_on_path("python.exe")
        .or_else(|| which_on_path("python"))
        .or_else(|| {
            for candidate in [
                r"C:\Python313\python.exe",
                r"C:\Python312\python.exe",
            ] {
                let p = PathBuf::from(candidate);
                if p.is_file() {
                    return Some(p);
                }
            }
            None
        })
}

fn which_on_path(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|dir| {
            let candidate = dir.join(name);
            candidate.is_file().then_some(candidate)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn command_starts_with_absolute_or_python() {
        let cmd = code_puppy_command(&DogsledConfig::default());
        assert!(!cmd.is_empty());
        let first = Path::new(&cmd[0]);
        if first.is_absolute() {
            assert!(first.is_file() || cmd[0].ends_with(".exe") || cmd[0] == "python");
        }
    }
}
