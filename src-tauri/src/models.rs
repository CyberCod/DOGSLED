use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum AgentState {
    Running,
    WaitingForInput,
    Done,
    Errored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum StepKind {
    UserInput,
    AgentTurnComplete,
    Handoff,
    Restore,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationStep {
    pub id: Uuid,
    pub session_id: Uuid,
    pub ordinal: u32,
    pub kind: StepKind,
    pub snapshot_oid: String,
    pub transcript_end_offset: usize,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub fork_point: Option<Uuid>,
    pub title: String,
    pub created_at: DateTime<Utc>,
    pub transcript_active_end: usize,
    pub last_snapshot_oid: Option<String>,
    pub cp_session_pkl: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionView {
    pub id: Uuid,
    pub display_name: String,
    pub parent_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStateEvent {
    pub panel: PanelSide,
    pub session_id: Uuid,
    pub state: AgentState,
    pub previous_state: AgentState,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PtyOutputEvent {
    pub panel: PanelSide,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileConflictEvent {
    pub path: String,
    pub disk_content: String,
    pub buffer_content: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileChangeKind {
    Create,
    Modify,
    Delete,
    Rename,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileChangedEvent {
    pub path: String,
    pub kind: FileChangeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelPreset {
    pub id: String,
    pub label: String,
    pub model: String,
    pub agent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanelPersona {
    pub name: String,
    pub agent: String,
    pub default_model: Option<String>,
    pub emoji: String,
    pub accent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanelPersonas {
    pub left: PanelPersona,
    pub right: PanelPersona,
}
