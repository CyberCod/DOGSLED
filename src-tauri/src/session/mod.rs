use crate::config::app_data_dir;
use crate::models::{ConversationStep, PanelSide, Session, SessionView};
use anyhow::{Context, Result};
use chrono::Utc;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use tempfile::NamedTempFile;
use uuid::Uuid;

pub struct SessionManager {
    sessions: RwLock<HashMap<Uuid, Session>>,
    steps: RwLock<Vec<ConversationStep>>,
    live: RwLock<HashMap<PanelSide, Uuid>>,
    data_dir: PathBuf,
}

impl SessionManager {
    pub fn new() -> Result<Self> {
        let data_dir = app_data_dir()?;
        fs::create_dir_all(&data_dir)?;
        // CP cannot resume conversation memory across runs (PTY replay ≠ agent state).
        // Always start with a clean slate; wipe any persisted session/step files.
        let _ = fs::remove_file(data_dir.join("sessions.json"));
        let _ = fs::remove_file(data_dir.join("steps.json"));
        Ok(Self {
            sessions: RwLock::new(HashMap::new()),
            steps: RwLock::new(Vec::new()),
            live: RwLock::new(HashMap::new()),
            data_dir,
        })
    }

    pub fn list_sessions(&self) -> Vec<SessionView> {
        let sessions = self.sessions.read();
        sessions
            .values()
            .map(|s| SessionView {
                id: s.id,
                display_name: self.display_name(s.id),
                parent_id: s.parent_id,
                created_at: s.created_at,
            })
            .collect()
    }

    pub fn get_session(&self, id: Uuid) -> Option<Session> {
        self.sessions.read().get(&id).cloned()
    }

    pub fn create_session(&self, title: impl Into<String>) -> Result<Session> {
        let session = Session {
            id: Uuid::new_v4(),
            parent_id: None,
            fork_point: None,
            title: title.into(),
            created_at: Utc::now(),
            transcript_active_end: 0,
            last_snapshot_oid: None,
            cp_session_pkl: None,
        };
        self.sessions.write().insert(session.id, session.clone());
        self.persist()?;
        Ok(session)
    }

    pub fn open_session(&self, id: Uuid, panel: PanelSide) -> Result<Session> {
        let other = match panel {
            PanelSide::Left => PanelSide::Right,
            PanelSide::Right => PanelSide::Left,
        };
        let live = self.live.read();
        if live.get(&other) == Some(&id) {
            drop(live);
            return self.fork_session(id, panel);
        }
        drop(live);
        self.live.write().insert(panel, id);
        self.sessions
            .read()
            .get(&id)
            .cloned()
            .context("session not found")
    }

    fn fork_session(&self, parent_id: Uuid, panel: PanelSide) -> Result<Session> {
        let parent = self
            .sessions
            .read()
            .get(&parent_id)
            .cloned()
            .context("parent not found")?;
        let child = Session {
            id: Uuid::new_v4(),
            parent_id: Some(parent_id),
            fork_point: parent.last_snapshot_oid.as_ref().and_then(|_| {
                self.steps
                    .read()
                    .iter()
                    .filter(|s| s.session_id == parent_id)
                    .last()
                    .map(|s| s.id)
            }),
            title: parent.title.clone(),
            created_at: Utc::now(),
            transcript_active_end: parent.transcript_active_end,
            last_snapshot_oid: parent.last_snapshot_oid.clone(),
            cp_session_pkl: parent.cp_session_pkl.clone(),
        };
        self.sessions.write().insert(child.id, child.clone());
        self.live.write().insert(panel, child.id);
        self.persist()?;
        Ok(child)
    }

    pub fn live_session(&self, panel: PanelSide) -> Option<Uuid> {
        self.live.read().get(&panel).copied()
    }

    pub fn display_name(&self, id: Uuid) -> String {
        let sessions = self.sessions.read();
        let Some(session) = sessions.get(&id) else {
            return "Unknown".into();
        };
        let segments = self.lineage_segments(id, &sessions);
        if segments.len() == 1 {
            return session.title.clone();
        }
        format!("{} [{}]", session.title, segments.join("."))
    }

    fn lineage_segments(&self, id: Uuid, sessions: &HashMap<Uuid, Session>) -> Vec<String> {
        let mut chain = Vec::new();
        let mut current = id;
        loop {
            let Some(s) = sessions.get(&current) else {
                break;
            };
            chain.push(current);
            current = match s.parent_id {
                Some(p) => p,
                None => break,
            };
        }
        chain.reverse();
        let mut result = Vec::new();
        for (i, sid) in chain.iter().enumerate() {
            let parent = sessions.get(&chain[i.saturating_sub(1)]).and_then(|s| s.parent_id);
            let idx = if i == 0 {
                continue;
            } else {
                sibling_index(*sid, parent, sessions)
            };
            result.push(idx.to_string());
        }
        result
    }

    pub fn append_step(&self, step: ConversationStep) -> Result<()> {
        {
            let mut sessions = self.sessions.write();
            let session = sessions
                .get_mut(&step.session_id)
                .context("session missing")?;
            session.last_snapshot_oid = Some(step.snapshot_oid.clone());
            session.transcript_active_end = step.transcript_end_offset;
        }
        self.steps.write().push(step);
        self.persist()?;
        Ok(())
    }

    pub fn steps_for_session(&self, session_id: Uuid) -> Vec<ConversationStep> {
        self.steps
            .read()
            .iter()
            .filter(|s| s.session_id == session_id)
            .cloned()
            .collect()
    }

    pub fn next_ordinal(&self, session_id: Uuid) -> u32 {
        self.steps
            .read()
            .iter()
            .filter(|s| s.session_id == session_id)
            .map(|s| s.ordinal)
            .max()
            .unwrap_or(0)
            + 1
    }

    pub fn set_cp_pkl(&self, session_id: Uuid, path: String) -> Result<()> {
        let mut sessions = self.sessions.write();
        let s = sessions.get_mut(&session_id).context("session")?;
        s.cp_session_pkl = Some(path);
        drop(sessions);
        self.persist()
    }

    pub fn cp_sessions_dir(&self) -> PathBuf {
        self.data_dir.join("cp_sessions")
    }

    fn persist(&self) -> Result<()> {
        let sessions: Vec<Session> = self.sessions.read().values().cloned().collect();
        let steps = self.steps.read().clone();
        atomic_write_json(&self.data_dir.join("sessions.json"), &sessions)?;
        atomic_write_json(&self.data_dir.join("steps.json"), &steps)?;
        Ok(())
    }

}

fn sibling_index(id: Uuid, parent_id: Option<Uuid>, sessions: &HashMap<Uuid, Session>) -> usize {
    let mut siblings: Vec<Uuid> = sessions
        .values()
        .filter(|s| s.parent_id == parent_id)
        .map(|s| s.id)
        .collect();
    siblings.sort_by_key(|sid| sessions.get(sid).map(|s| s.created_at));
    siblings.iter().position(|&sid| sid == id).unwrap_or(0) + 1
}

fn atomic_write_json<T: serde::Serialize>(path: &PathBuf, value: &T) -> Result<()> {
    let parent = path.parent().context("parent")?;
    fs::create_dir_all(parent)?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(tmp.as_file_mut(), value)?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fork_when_other_panel_live() {
        let mgr = SessionManager {
            sessions: RwLock::new(HashMap::new()),
            steps: RwLock::new(Vec::new()),
            live: RwLock::new(HashMap::new()),
            data_dir: std::env::temp_dir().join("dogsled-test"),
        };
        let s = Session {
            id: Uuid::new_v4(),
            parent_id: None,
            fork_point: None,
            title: "main".into(),
            created_at: Utc::now(),
            transcript_active_end: 0,
            last_snapshot_oid: None,
            cp_session_pkl: None,
        };
        mgr.sessions.write().insert(s.id, s.clone());
        mgr.live.write().insert(PanelSide::Left, s.id);
        let child = mgr.fork_session(s.id, PanelSide::Right).unwrap();
        assert_eq!(child.parent_id, Some(s.id));
        assert_ne!(child.id, s.id);
    }
}
