mod config;
mod files;
mod handoff;
mod models;
pub mod parser;
mod pty;
mod session;
mod snapshot;
mod state;
mod transcript;

use chrono::Utc;
use handoff::{HandoffMode, HandoffRouter};
use models::{
    ConversationStep, ModelPreset, PanelPersona, PanelPersonas, PanelSide, Session, SessionView,
    StepKind,
};
use state::AppState;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, State};
use uuid::Uuid;

#[tauri::command]
fn list_sessions(state: State<'_, Arc<AppState>>) -> Vec<SessionView> {
    state.sessions.list_sessions()
}

#[tauri::command]
fn create_session(state: State<'_, Arc<AppState>>, title: String) -> Result<Session, String> {
    state.sessions.create_session(title).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_session(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    panel: String,
    model: Option<String>,
) -> Result<Session, String> {
    let panel = parse_panel(&panel)?;
    let id = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let session = state
        .sessions
        .open_session(id, panel)
        .map_err(|e| e.to_string())?;
    let persona = state.config.panels.for_side(panel);
    let model = model
        .filter(|m| !m.is_empty())
        .or_else(|| persona.default_model.clone());
    let agent = persona.agent.clone();
    let resume = session
        .cp_session_pkl
        .as_ref()
        .map(PathBuf::from);
    let cwd = state.files.lock().workspace().cloned();
    state
        .pty
        .spawn(panel, session.id, app, resume, model, agent, cwd)
        .map_err(|e| e.to_string())?;
    Ok(session)
}

#[tauri::command]
fn get_model_presets(state: State<'_, Arc<AppState>>) -> Vec<ModelPreset> {
    AppState::model_presets(&state.config)
}

#[tauri::command]
fn get_panel_personas(state: State<'_, Arc<AppState>>) -> PanelPersonas {
    let to_persona = |p: &config::PanelConfig| PanelPersona {
        name: p.name.clone(),
        agent: p.agent.clone(),
        default_model: p.default_model.clone(),
        emoji: p.emoji.clone(),
        accent: p.accent.clone(),
    };
    PanelPersonas {
        left: to_persona(&state.config.panels.left),
        right: to_persona(&state.config.panels.right),
    }
}

#[tauri::command]
fn set_workspace(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<(), String> {
    let path = PathBuf::from(path);
    {
        let mut files = state.files.lock();
        files.load_ignore(&path);
        files
            .set_workspace(path.clone(), app.clone())
            .map_err(|e| e.to_string())?;
    }
    let store = snapshot::ShadowGitStore::open(&path, &state.config).map_err(|e| e.to_string())?;
    *state.snapshots.lock() = Some(store);
    Ok(())
}

#[tauri::command]
fn get_workspace_files(state: State<'_, Arc<AppState>>) -> Result<Vec<String>, String> {
    state.files.lock().list_files().map_err(|e| e.to_string())
}

#[tauri::command]
fn read_file(state: State<'_, Arc<AppState>>, path: String) -> Result<String, String> {
    state.files.lock().read_file(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn write_file(
    state: State<'_, Arc<AppState>>,
    path: String,
    content: String,
) -> Result<(), String> {
    state
        .files
        .lock()
        .write_file(&path, &content)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_new_file(state: State<'_, Arc<AppState>>, path: String) -> Result<(), String> {
    state
        .files
        .lock()
        .create_new_file(&path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_folder(state: State<'_, Arc<AppState>>, path: String) -> Result<(), String> {
    state
        .files
        .lock()
        .create_folder(&path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_path(state: State<'_, Arc<AppState>>, path: String) -> Result<(), String> {
    state
        .files
        .lock()
        .delete_path(&path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn rename_path(
    state: State<'_, Arc<AppState>>,
    old_path: String,
    new_path: String,
) -> Result<(), String> {
    state
        .files
        .lock()
        .rename_path(&old_path, &new_path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn mark_file_dirty(state: State<'_, Arc<AppState>>, path: String) {
    state.files.lock().mark_dirty(&path);
}

#[tauri::command]
fn pty_input(
    state: State<'_, Arc<AppState>>,
    panel: String,
    data: String,
) -> Result<(), String> {
    let panel = parse_panel(&panel)?;
    let bytes = data.into_bytes();
    state.pty.write_input(panel, &bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn pty_resize(
    state: State<'_, Arc<AppState>>,
    panel: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let panel = parse_panel(&panel)?;
    state
        .pty
        .resize(panel, cols, rows)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn handoff_content(
    state: State<'_, Arc<AppState>>,
    from: String,
    to: String,
    content: String,
    mode: String,
) -> Result<(), String> {
    let from = parse_panel(&from)?;
    let to = parse_panel(&to)?;
    let mode = if mode == "planner" {
        HandoffMode::PlannerExecutor
    } else {
        HandoffMode::Verification
    };
    HandoffRouter::send(&state.pty, from, to, &content, mode).map_err(|e| e.to_string())
}

#[tauri::command]
fn restore_to_step(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    step_id: String,
) -> Result<(), String> {
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    let step_id = Uuid::parse_str(&step_id).map_err(|e| e.to_string())?;
    let step = state
        .sessions
        .steps_for_session(session_id)
        .into_iter()
        .find(|s| s.id == step_id)
        .ok_or("step not found")?;
    let store = state.snapshots.lock();
    let store = store.as_ref().ok_or("no snapshot store")?;
    store.checkout(&step.snapshot_oid).map_err(|e| e.to_string())?;
    let restore = ConversationStep {
        id: Uuid::new_v4(),
        session_id,
        ordinal: state.sessions.next_ordinal(session_id),
        kind: StepKind::Restore,
        snapshot_oid: step.snapshot_oid.clone(),
        transcript_end_offset: step.transcript_end_offset,
        created_at: Utc::now(),
    };
    state
        .sessions
        .append_step(restore)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn record_agent_step(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    kind: String,
    transcript_end: usize,
) -> Result<ConversationStep, String> {
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    let kind = match kind.as_str() {
        "UserInput" => StepKind::UserInput,
        "Handoff" => StepKind::Handoff,
        "Restore" => StepKind::Restore,
        _ => StepKind::AgentTurnComplete,
    };
    let session = state
        .sessions
        .get_session(session_id)
        .ok_or("session not found")?;
    let step_id = Uuid::new_v4();
    let store_guard = state.snapshots.lock();
    let store = store_guard.as_ref().ok_or("no snapshots")?;
    let oid = store
        .snapshot_for_step(
            kind,
            &step_id.to_string(),
            session.last_snapshot_oid.as_deref(),
            &state.ignore_patterns,
        )
        .map_err(|e| e.to_string())?;
    let step = ConversationStep {
        id: step_id,
        session_id,
        ordinal: state.sessions.next_ordinal(session_id),
        kind,
        snapshot_oid: oid,
        transcript_end_offset: transcript_end,
        created_at: Utc::now(),
    };
    state
        .sessions
        .append_step(step.clone())
        .map_err(|e| e.to_string())?;
    Ok(step)
}

#[tauri::command]
fn get_session_steps(
    state: State<'_, Arc<AppState>>,
    session_id: String,
) -> Result<Vec<ConversationStep>, String> {
    let id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    Ok(state.sessions.steps_for_session(id))
}

fn parse_panel(s: &str) -> Result<PanelSide, String> {
    match s.to_lowercase().as_str() {
        "left" => Ok(PanelSide::Left),
        "right" => Ok(PanelSide::Right),
        _ => Err(format!("invalid panel: {s}")),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt::init();
    let state = AppState::new().expect("app state");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_keyring::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            list_sessions,
            create_session,
            open_session,
            get_model_presets,
            get_panel_personas,
            set_workspace,
            get_workspace_files,
            read_file,
            write_file,
            create_new_file,
            create_folder,
            delete_path,
            rename_path,
            mark_file_dirty,
            pty_input,
            pty_resize,
            handoff_content,
            restore_to_step,
            record_agent_step,
            get_session_steps,
        ])
        .run(tauri::generate_context!())
        .expect("error running dogsled");
}
