use crate::models::{FileChangeKind, FileChangedEvent, FileConflictEvent};
use anyhow::{bail, Context, Result};
use notify::event::{ModifyKind, RemoveKind};
use notify_debouncer_full::{new_debouncer, DebounceEventResult};
use notify::{EventKind, RecursiveMode};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const SUPPRESS_TTL: Duration = Duration::from_millis(500);

pub struct FileService {
    workspace: Option<PathBuf>,
    ignore: Vec<String>,
    debounce_ms: u64,
    dirty_buffers: Arc<Mutex<HashSet<String>>>,
    suppressed: Arc<Mutex<HashMap<String, Instant>>>,
    // Type-erased: `new_debouncer`'s cache generic differs by platform
    // (FileIdMap on Windows, NoCache on Linux). We only need to keep it alive.
    _debouncer: Option<Box<dyn std::any::Any + Send + Sync>>,
}

impl FileService {
    pub fn new(debounce_ms: u64) -> Self {
        Self {
            workspace: None,
            ignore: default_ignore(),
            debounce_ms,
            dirty_buffers: Arc::new(Mutex::new(HashSet::new())),
            suppressed: Arc::new(Mutex::new(HashMap::new())),
            _debouncer: None,
        }
    }

    pub fn set_workspace(&mut self, path: PathBuf, app: AppHandle) -> Result<()> {
        self.workspace = Some(path.clone());
        self.start_watcher(path, app)?;
        Ok(())
    }

    pub fn workspace(&self) -> Option<&PathBuf> {
        self.workspace.as_ref()
    }

    pub fn load_ignore(&mut self, workspace: &Path) {
        let dogsled_ignore = workspace.join(".dogsledignore");
        if dogsled_ignore.exists() {
            if let Ok(text) = std::fs::read_to_string(dogsled_ignore) {
                for line in text.lines() {
                    let line = line.trim();
                    if !line.is_empty() && !line.starts_with('#') {
                        self.ignore.push(line.to_string());
                    }
                }
            }
        }
    }

    pub fn mark_dirty(&self, path: &str) {
        self.dirty_buffers.lock().insert(normalize_rel(path));
    }

    pub fn clear_dirty(&self, path: &str) {
        self.dirty_buffers.lock().remove(&normalize_rel(path));
    }

    pub fn is_dirty(&self, path: &str) -> bool {
        self.dirty_buffers.lock().contains(&normalize_rel(path))
    }

    pub fn suppress_watcher_for(&self, paths: &[&str]) {
        let mut sup = self.suppressed.lock();
        let now = Instant::now();
        for p in paths {
            sup.insert(normalize_rel(p), now);
        }
    }

    fn is_suppressed(&self, rel: &str) -> bool {
        let mut sup = self.suppressed.lock();
        let now = Instant::now();
        sup.retain(|_, t| now.duration_since(*t) < SUPPRESS_TTL);
        sup.contains_key(rel)
    }

    pub fn read_file(&self, rel: &str) -> Result<String> {
        let root = self.workspace.as_ref().context("no workspace")?;
        let path = resolve_in_workspace(root, rel, true)?;
        Ok(std::fs::read_to_string(path)?)
    }

    pub fn write_file(&self, rel: &str, content: &str) -> Result<()> {
        let path = if Path::new(rel).is_absolute() {
            PathBuf::from(rel)
        } else {
            let root = self.workspace.as_ref().context("no workspace")?;
            resolve_in_workspace(root, rel, false)?
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, content)?;
        if !Path::new(rel).is_absolute() {
            self.suppress_watcher_for(&[rel]);
            self.clear_dirty(rel);
        }
        Ok(())
    }

    pub fn create_new_file(&self, rel: &str) -> Result<()> {
        let root = self.workspace.as_ref().context("no workspace")?;
        let rel = normalize_rel(rel);
        let path = resolve_in_workspace(root, &rel, false)?;
        if path.exists() {
            bail!("file already exists: {rel}");
        }
        self.suppress_watcher_for(&[&rel]);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, "")?;
        Ok(())
    }

    pub fn create_folder(&self, rel: &str) -> Result<()> {
        let root = self.workspace.as_ref().context("no workspace")?;
        let rel = normalize_rel(rel);
        let path = resolve_in_workspace(root, &rel, false)?;
        self.suppress_watcher_for(&[&rel]);
        std::fs::create_dir_all(path)?;
        Ok(())
    }

    pub fn delete_path(&self, rel: &str) -> Result<()> {
        let root = self.workspace.as_ref().context("no workspace")?;
        let rel = normalize_rel(rel);
        let path = resolve_in_workspace(root, &rel, true)?;
        self.suppress_watcher_for(&[&rel]);
        if path.is_dir() {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path)?;
        }
        self.clear_dirty(&rel);
        Ok(())
    }

    pub fn rename_path(&self, old_rel: &str, new_rel: &str) -> Result<()> {
        let root = self.workspace.as_ref().context("no workspace")?;
        let old_rel = normalize_rel(old_rel);
        let new_rel = normalize_rel(new_rel);
        let from = resolve_in_workspace(root, &old_rel, true)?;
        let to = resolve_in_workspace(root, &new_rel, false)?;
        if to.exists() {
            bail!("destination already exists: {new_rel}");
        }
        self.suppress_watcher_for(&[&old_rel, &new_rel]);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(from, to)?;
        let mut dirty = self.dirty_buffers.lock();
        if dirty.remove(&old_rel) {
            dirty.insert(new_rel.clone());
        }
        Ok(())
    }

    pub fn list_files(&self) -> Result<Vec<String>> {
        let root = self.workspace.as_ref().context("no workspace")?;
        let mut out = Vec::new();
        walk(root, root, &self.ignore, &mut out)?;
        out.sort();
        Ok(out)
    }

    fn start_watcher(&mut self, workspace: PathBuf, app: AppHandle) -> Result<()> {
        let ignore = self.ignore.clone();
        let dirty = self.dirty_buffers.clone();
        let suppressed = self.suppressed.clone();
        let workspace_clone = workspace.clone();
        let mut debouncer = new_debouncer(
            Duration::from_millis(self.debounce_ms),
            None,
            move |res: DebounceEventResult| {
                if let Ok(events) = res {
                    for debounced in events {
                        let kind = map_event_kind(&debounced.event.kind);
                        for path in debounced.event.paths {
                            let rel = path
                                .strip_prefix(&workspace_clone)
                                .ok()
                                .map(|p| normalize_rel(&p.to_string_lossy()));
                            let Some(rel) = rel else { continue };
                            if ignore.iter().any(|ig| rel.contains(ig.trim_end_matches('/'))) {
                                continue;
                            }
                            {
                                let mut sup = suppressed.lock();
                                let now = Instant::now();
                                sup.retain(|_, t| now.duration_since(*t) < SUPPRESS_TTL);
                                if sup.contains_key(&rel) {
                                    continue;
                                }
                            }
                            if dirty.lock().contains(&rel) {
                                if kind == FileChangeKind::Modify {
                                    if let Ok(disk) = std::fs::read_to_string(&path) {
                                        let _ = app.emit(
                                            "file-conflict",
                                            FileConflictEvent {
                                                path: rel.clone(),
                                                disk_content: disk,
                                                buffer_content: String::new(),
                                            },
                                        );
                                    }
                                }
                            } else {
                                let _ = app.emit(
                                    "file-changed",
                                    FileChangedEvent {
                                        path: rel,
                                        kind,
                                        old_path: None,
                                    },
                                );
                            }
                        }
                    }
                }
            },
        )?;
        debouncer.watch(&workspace, RecursiveMode::Recursive)?;
        self._debouncer = Some(Box::new(debouncer));
        Ok(())
    }
}

fn map_event_kind(kind: &EventKind) -> FileChangeKind {
    match kind {
        EventKind::Create(_) => FileChangeKind::Create,
        EventKind::Modify(ModifyKind::Name(_)) => FileChangeKind::Rename,
        EventKind::Modify(_) => FileChangeKind::Modify,
        EventKind::Remove(RemoveKind::Folder | RemoveKind::Any | RemoveKind::File) => {
            FileChangeKind::Delete
        }
        _ => FileChangeKind::Modify,
    }
}

pub fn normalize_rel(rel: &str) -> String {
    rel.replace('\\', "/")
}

pub fn resolve_in_workspace(root: &Path, rel: &str, must_exist: bool) -> Result<PathBuf> {
    let rel = normalize_rel(rel);
    if rel.is_empty() {
        bail!("empty path");
    }
    if Path::new(&rel).is_absolute() {
        bail!("absolute paths not allowed");
    }
    for comp in Path::new(&rel).components() {
        if matches!(comp, Component::ParentDir) {
            bail!("path traversal not allowed");
        }
    }
    let joined = root.join(&rel);
    let root_canon = root.canonicalize().context("workspace canonicalize")?;
    if must_exist {
        let canon = joined.canonicalize().context("path not found")?;
        if !canon.starts_with(&root_canon) {
            bail!("path escapes workspace");
        }
        Ok(canon)
    } else {
        if let Some(parent) = joined.parent() {
            if parent.exists() {
                let parent_canon = parent.canonicalize()?;
                if !parent_canon.starts_with(&root_canon) {
                    bail!("path escapes workspace");
                }
            } else if !parent.starts_with(root) {
                bail!("path escapes workspace");
            }
        }
        Ok(joined)
    }
}

fn walk(
    root: &Path,
    dir: &Path,
    ignore: &[String],
    out: &mut Vec<String>,
) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let rel = path.strip_prefix(root)?.to_string_lossy().to_string();
        let rel = normalize_rel(&rel);
        if ignore.iter().any(|ig| rel.contains(ig.trim_end_matches('/'))) {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, ignore, out)?;
        } else {
            out.push(rel);
        }
    }
    Ok(())
}

fn default_ignore() -> Vec<String> {
    vec![
        "node_modules/".into(),
        "target/".into(),
        ".git/".into(),
        ".env".into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn rejects_traversal() {
        let dir = TempDir::new().unwrap();
        assert!(resolve_in_workspace(dir.path(), "../etc/passwd", false).is_err());
    }

    #[test]
    fn create_file_in_workspace() {
        let dir = TempDir::new().unwrap();
        let svc = FileService::new(300);
        let mut svc = svc;
        svc.workspace = Some(dir.path().to_path_buf());
        svc.create_new_file("src/new.ts").unwrap();
        assert!(dir.path().join("src/new.ts").exists());
    }
}
