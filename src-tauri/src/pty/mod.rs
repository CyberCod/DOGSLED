use crate::config::{app_data_dir, code_puppy_command, DogsledConfig};
use crate::models::{AgentState, AgentStateEvent, PanelSide, PtyOutputEvent};
use crate::parser::VtScreenParser;
use crate::transcript::TranscriptStore;
use anyhow::{Context, Result};
use chrono::Utc;
use parking_lot::Mutex;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

#[derive(Clone, Serialize)]
pub struct PtyStatusEvent {
    pub panel: PanelSide,
    pub message: String,
    pub ok: bool,
}

pub struct PtySession {
    pub session_id: Uuid,
    pub writer: Arc<Mutex<Box<dyn Write + Send>>>,
    pub master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    pub child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    pub last_active: Instant,
}

pub struct PtyManager {
    config: DogsledConfig,
    active: Mutex<HashMap<PanelSide, PtySession>>,
    background: Mutex<HashMap<Uuid, PtySession>>,
    parsers: Arc<Mutex<HashMap<PanelSide, VtScreenParser>>>,
    states: Arc<Mutex<HashMap<PanelSide, AgentState>>>,
}

impl PtyManager {
    pub fn new(config: DogsledConfig) -> Self {
        Self {
            config,
            active: Mutex::new(HashMap::new()),
            background: Mutex::new(HashMap::new()),
            parsers: Arc::new(Mutex::new(HashMap::new())),
            states: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn spawn(
        &self,
        panel: PanelSide,
        session_id: Uuid,
        app: AppHandle,
        resume_pkl: Option<PathBuf>,
        model: Option<String>,
        agent: String,
        cwd: Option<PathBuf>,
    ) -> Result<()> {
        self.detach_to_background(panel);

        let pty_system = native_pty_system();
        let size = PtySize {
            rows: 40,
            cols: 120,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = pty_system.openpty(size).context("openpty")?;

        let argv = code_puppy_command(&self.config);
        let mut cmd = CommandBuilder::new(&argv[0]);
        for arg in argv.iter().skip(1) {
            cmd.arg(arg);
        }
        cmd.arg("-i");
        if !agent.is_empty() {
            cmd.arg("-a");
            cmd.arg(&agent);
        }
        if let Some(m) = &model {
            if !m.is_empty() {
                cmd.arg("-m");
                cmd.arg(m);
            }
        }
        if let Some(pkl) = &resume_pkl {
            cmd.arg("-r");
            cmd.arg(pkl.to_string_lossy().as_ref());
        }
        if let Some(dir) = &cwd {
            if dir.is_dir() {
                cmd.cwd(dir);
            }
        }

        let spawn_label = format!("{} {}", argv.join(" "), if model.is_some() { "-m ..." } else { "" });
        let child = pair
            .slave
            .spawn_command(cmd)
            .with_context(|| format!("spawn code-puppy: {spawn_label}"))?;
        drop(pair.slave);

        let child: Arc<Mutex<Box<dyn Child + Send + Sync>>> = Arc::new(Mutex::new(child));

        let mut reader = pair.master.try_clone_reader().context("reader")?;
        let writer = pair.master.take_writer().context("writer")?;
        let writer = Arc::new(Mutex::new(writer));
        let master: Arc<Mutex<Box<dyn MasterPty + Send>>> = Arc::new(Mutex::new(pair.master));

        let app_data = app_data_dir()?;
        let mut transcript = TranscriptStore::for_session(&app_data, session_id)?;

        let batch_ms = self.config.pty.output_batch_ms;
        let batch_bytes = self.config.pty.output_batch_bytes;
        let parsers = self.parsers.clone();
        let states = self.states.clone();
        let app_reader = app.clone();
        let child_watch = child.clone();

        self.parsers
            .lock()
            .insert(panel, VtScreenParser::new(120, 40));
        self.states
            .lock()
            .insert(panel, AgentState::Running);

        let _ = app.emit(
            "pty-status",
            PtyStatusEvent {
                panel,
                message: format!("Starting Code Puppy ({spawn_label})…"),
                ok: true,
            },
        );

        thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut batch = Vec::new();
            let mut last_flush = Instant::now();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let chunk = &buf[..n];
                        let _ = transcript.append(chunk);

                        {
                            let mut ps = parsers.lock();
                            let parser = ps
                                .entry(panel)
                                .or_insert_with(|| VtScreenParser::new(120, 40));
                            parser.feed(chunk);
                            let new_state = parser.detect_state();
                            let prev = {
                                let mut st = states.lock();
                                let prev = st.get(&panel).copied().unwrap_or(AgentState::Running);
                                if prev != new_state {
                                    st.insert(panel, new_state);
                                }
                                prev
                            };
                            if prev != new_state {
                                let _ = app_reader.emit(
                                    "agent-state-changed",
                                    AgentStateEvent {
                                        panel,
                                        session_id,
                                        state: new_state,
                                        previous_state: prev,
                                        timestamp: Utc::now(),
                                    },
                                );
                            }
                        }

                        batch.extend_from_slice(chunk);
                        let due = last_flush.elapsed() >= Duration::from_millis(batch_ms);
                        if due || batch.len() >= batch_bytes {
                            flush_batch(&app_reader, panel, &mut batch);
                            last_flush = Instant::now();
                        }
                    }
                    Err(e) => {
                        let _ = app_reader.emit(
                            "pty-status",
                            PtyStatusEvent {
                                panel,
                                message: format!("PTY read error: {e}"),
                                ok: false,
                            },
                        );
                        break;
                    }
                }
            }
            if !batch.is_empty() {
                flush_batch(&app_reader, panel, &mut batch);
            }
            let mut child_guard = child_watch.lock();
            if let Ok(Some(status)) = child_guard.try_wait() {
                let _ = app_reader.emit(
                    "pty-status",
                    PtyStatusEvent {
                        panel,
                        message: format!("Code Puppy exited ({status})"),
                        ok: false,
                    },
                );
            } else {
                let _ = app_reader.emit(
                    "pty-status",
                    PtyStatusEvent {
                        panel,
                        message: "Code Puppy process ended".into(),
                        ok: false,
                    },
                );
            }
        });

        let session = PtySession {
            session_id,
            writer: writer.clone(),
            master: master.clone(),
            child: child.clone(),
            last_active: Instant::now(),
        };
        self.active.lock().insert(panel, session);
        Ok(())
    }

    pub fn write_input(&self, panel: PanelSide, data: &[u8]) -> Result<()> {
        let active = self.active.lock();
        let session = active.get(&panel).context("no active pty")?;
        let mut w = session.writer.lock();
        w.write_all(data)?;
        w.flush()?;
        Ok(())
    }

    pub fn write_bracketed_paste(&self, panel: PanelSide, text: &str) -> Result<()> {
        let wrapped = format!("\x1b[200~{text}\x1b[201~");
        self.write_input(panel, wrapped.as_bytes())
    }

    pub fn resize(&self, panel: PanelSide, cols: u16, rows: u16) -> Result<()> {
        if let Some(session) = self.active.lock().get(&panel) {
            session.master.lock().resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })?;
        }
        if let Some(parser) = self.parsers.lock().get_mut(&panel) {
            parser.resize(cols, rows);
        }
        Ok(())
    }

    fn detach_to_background(&self, panel: PanelSide) {
        if let Some(session) = self.active.lock().remove(&panel) {
            self.background.lock().insert(session.session_id, session);
            self.evict_if_needed();
        }
    }

    fn evict_if_needed(&self) {
        let max = self.config.sessions.max_background;
        let mut bg = self.background.lock();
        while bg.len() > max {
            if let Some(oldest) = bg
                .iter()
                .min_by_key(|(_, s)| s.last_active)
                .map(|(id, _)| *id)
            {
                bg.remove(&oldest);
            } else {
                break;
            }
        }
    }
}

fn flush_batch(app: &AppHandle, panel: PanelSide, batch: &mut Vec<u8>) {
    if batch.is_empty() {
        return;
    }
    let data = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &batch);
    let _ = app.emit("pty-output", PtyOutputEvent { panel, data });
    batch.clear();
}
