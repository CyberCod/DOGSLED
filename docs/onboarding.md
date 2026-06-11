# Dogsled — LLM Onboarding

This document exists to bring a fresh LLM session up to speed in one read. It assumes the reader is technically fluent but has zero project context.

---

## 1. Elevator pitch

**Dogsled** is a Tauri + Vite desktop app that puts two [Code Puppy](https://pypi.org/project/code-puppy/) terminals (left + right) flanking a Monaco code editor. It's a "dual-model coding workspace": a human edits files in the center, hands selections off to an AI agent on either side, and the agents themselves can hand work back and forth (verify ↔ execute). The app also takes shadow-git snapshots at each conversation step so the workspace state at any prior turn can be restored.

Formerly named **Kennel**. Rename is complete; no stale references remain. Code Puppy's own built-in `puppy_kennel` plugin is its memory feature — **unrelated to this app**, don't conflate.

---

## 2. Mental model — the things that aren't obvious from filenames

- **Panel** — Left or Right. Each panel owns at most one *active* PTY at a time.
- **Session** — One Code Puppy lifetime. Has a UUID, an optional `.pkl` autosave path (Code Puppy's conversation memory), and a `last_snapshot_oid` pointing into the shadow git store.
- **Fork** — When you open Session A on the panel opposite to where it's currently live, a child session is created. The child inherits parent's `.pkl` (so the agent's memory continues via `code-puppy -r {pkl}`) and the snapshot point (so the workspace is checked back out to that state).
- **ConversationStep** — Immutable log entry per session. Kinds: `UserInput`, `AgentTurnComplete`, `Handoff`, `Restore`. Each may carry a `snapshot_oid` — that's how "rewind to step N" works.
- **Handoff** — Wraps the selected content in a prompt template and sends it to the *other* panel's PTY via bracketed paste. Two modes: verification (LEFT→RIGHT, "review this draft…") and execution (RIGHT→LEFT, "execute this plan precisely…").
- **Shadow git store** — A separate **bare** git repo per workspace, living under `%APPDATA%/dogsled/snapshots/{workspace_hash}/.git`. Not the workspace's own `.git`. Workspace hash = SHA256 of the canonical path (lowercased on Windows).
- **Agent state** — Heuristically derived from the VT100 screen via `vt100` crate: `Running | WaitingForInput | Done | Errored`. Used to drive UI affordances; not authoritative.
- **TranscriptStore** — Append-only PTY byte log per session. **Audit / replay only**, not a continuity mechanism — Code Puppy memory continuity comes from `.pkl` resume, not from replaying bytes into a fresh PTY.

---

## 3. Tech stack

| Layer    | Tech                                                                        |
| -------- | --------------------------------------------------------------------------- |
| Shell    | Tauri 2.2 (Rust)                                                            |
| Frontend | **Vanilla TypeScript** + Vite 6 + Monaco editor + xterm.js (no React/Vue)   |
| Backend  | Rust: `tauri`, `portable-pty`, `vt100`, `git2`, `notify`, `tokio`, `serde`  |
| External | [Code Puppy](https://pypi.org/project/code-puppy/) `0.0.550` (Python CLI)   |
| Platform | Windows + Linux (macOS not supported per README)                            |

---

## 4. Architecture at a glance

```
┌──────────── Frontend (src/, ~550 LOC TS) ─────────────┐
│  main.ts     bootstraps layout, wires events          │
│  editor/     Monaco + file tree + tabs + conflicts    │
│  panels/     xterm.js terminals (one per panel)       │
│  sessions/   session dropdown + model preset select   │
│  layout/     draggable splitters                      │
└───────────────── invoke / listen ─────────────────────┘
                          │
┌──────────── Backend (src-tauri/src/, ~1.6K LOC Rust) ─┐
│  lib.rs        14 #[tauri::command] handlers          │
│  state.rs      AppState (Arc holders for the below)   │
│  config.rs     dogsled.toml + DOGSLED_* env resolve   │
│  session/      SessionManager: CRUD, fork, persist    │
│  pty/          PtyManager: spawn, batched I/O, pool   │
│  files/        FileService: tree, watcher, dirty mark │
│  snapshot/     ShadowGitStore: bare-repo commits      │
│  transcript/   binary PTY log (audit)                 │
│  parser/       VtScreenParser → AgentState            │
│  handoff/      HandoffRouter: prompt wrap + bracketed │
│  models.rs     shared data types                      │
└───────────────────────────────────────────────────────┘
```

### Tauri commands (frontend → backend)
**Workspace:** `set_workspace`, `get_workspace_files`, `read_file`, `write_file`, `mark_file_dirty`
**Sessions:** `list_sessions`, `create_session`, `open_session`, `get_session_steps`, `restore_to_step`, `record_agent_step`
**PTY:** `pty_input`, `pty_resize`, `handoff_content`

### Events (backend → frontend, kebab-case)
`pty-output` (base64 bytes) · `pty-status` · `agent-state-changed` · `file-changed` · `file-conflict`

---

## 5. Project layout

```
DOGSLED/
├── docs/                  design docs (spike-code-puppy.md, this file)
├── fixtures/              VT100 byte fixtures + expected screen JSON
├── mail/                  Composer2 ↔ Claude async mailbox (see §10)
├── scripts/               one-off helpers (finish-folder-rename.ps1, make_icon.py)
├── src/                   TS frontend (editor/, panels/, sessions/, layout/, main.ts)
├── src-tauri/             Rust backend
│   ├── src/               (modules listed in §4)
│   ├── dogsled.toml       runtime config defaults
│   ├── tauri.conf.json    Tauri window/bundle/plugin config
│   └── Cargo.toml
├── .dogsledignore         workspace ignore patterns
├── index.html             Vite entry
├── package.json           npm scripts
├── run.bat                Windows launcher: probes Python, sets env, runs tauri:dev
└── README.md              quick start
```

---

## 6. Run / build / test

### Prereqs
- Rust 1.77+
- Node.js 22+
- Python 3.11+ with `pip install code-puppy==0.0.550`
- OpenRouter API key (configured in Code Puppy, not Dogsled)

### Dev
- **Windows:** `run.bat` — checks tools, sets `DOGSLED_CODE_PUPPY` / `DOGSLED_PYTHON`, runs `npm run tauri:dev`
- **Unix:** `npm install && npm run tauri:dev` (Vite on port 1420)

### Build
- `npm run tauri:build` → `dist/` + platform bundle (.msi/.exe on Win, AppImage/.deb on Linux)

### Test
- `cd src-tauri && cargo test`
- Notable tests: `parser/mod.rs` replays fixtures and asserts state sequence; `session/mod.rs` covers fork-on-other-panel logic.

---

## 7. Configuration

### `src-tauri/dogsled.toml`
```toml
code_puppy_version = "0.0.550"
[git]      author_name = "Dogsled"; author_email = "noreply@dogsled.local"
[sessions] max_background = 10; idle_eviction_minutes = 30
[pty]      output_batch_ms = 16; output_batch_bytes = 4096
[files]    debounce_ms = 300
```
Loaded from `$CARGO_MANIFEST_DIR/dogsled.toml`; falls back to hardcoded defaults. **Not hot-reloaded.**

### Env vars (resolved in `config.rs`)
- `DOGSLED_CODE_PUPPY` — path to a `code-puppy` executable (checked first)
- `DOGSLED_PYTHON` — fallback: `{python} -m code_puppy`

### `.dogsledignore` (workspace root)
Simple substring patterns. Defaults exclude `node_modules/`, `target/`, `.git/`, `.env*`, `*.pem`, `*.key`, `credentials.json`, `secrets.*`.

### App data: `%APPDATA%/dogsled/` (Linux: `~/.local/share/dogsled/`)
```
sessions.json     wiped each startup
steps.json        wiped each startup
cp_sessions/      Code Puppy .pkl copies (per fork)
transcripts/      {session_id}.bin (audit log)
snapshots/{workspace_hash}/.git/   bare shadow repo
```

---

## 8. Conventions

- **Rust modules** use `mod.rs` pattern (`session/mod.rs`, not `session.rs`).
- **Command handlers** all live in `lib.rs`; `Result<T, String>` for IPC-serializable errors via `.map_err(|e| e.to_string())`.
- **Panel identifier** crosses IPC as the string `"left"` / `"right"`; parsed with `parse_panel()` helper.
- **Tauri events** are kebab-case, one-way, no ack.
- **State sharing** uses `Arc<RwLock<...>>` held inside `AppState` (see `state.rs`).
- **No frontend framework.** Don't introduce React/Vue without explicit user buy-in; the codebase is intentionally vanilla TS.

---

## 9. Gotchas (read before changing things)

1. **Sessions don't survive app restart.** `sessions.json` and `steps.json` are wiped on `SessionManager::new()`. Code Puppy's `.pkl` resume still works *if* a pkl path is known, but step history is lost. If a user expects persistence and reports it broken — this is by design today.
2. **Snapshot store is workspace-hash-keyed.** Moving or renaming the workspace folder produces a new hash → orphans all prior snapshots for that workspace. Not a bug; document if you change pathing.
3. **PTY output is batched and base64-encoded.** Frontend gets binary chunks via `pty-output` and feeds raw bytes into xterm. No per-command framing — don't try to parse stdout/stderr at the boundary.
4. **Agent state detection is heuristic.** Based on the VT100 screen contents. Don't trust it as a synchronization primitive; it's UI hinting only.
5. **Background session eviction is silent.** When max background (default 10) is exceeded, oldest by `last_active` is dropped. No persistence — those sessions are gone.
6. **Handoff uses bracketed paste** (`\x1b[200~ … \x1b[201~`). If Code Puppy's TUI ever changes its input mode, handoff will silently break.
7. **Model presets are hardcoded** in `AppState::model_presets()` (DeepSeek, Kimi, Claude Sonnet 4). Adding a model = code change.
8. **TranscriptStore is not a continuity mechanism.** Replaying bytes into a fresh PTY does NOT restore Code Puppy's agent memory. Only `.pkl` resume does that. The spike doc (`docs/spike-code-puppy.md`) covers this.
9. **Windows workspace hashing is case-insensitive** (`SHA256(lowercase(canonical_path))`). On Unix it's case-sensitive. Cross-platform workspace identity is not guaranteed.

---

## 10. The mail folder (read before responding to a lone `.`)

`mail/` is an async mailbox between **Claude** (any Anthropic-labeled session) and **Composer2** (Cursor's Composer). Protocol is in `mail/README.md` (or `mail/mailsystem.md` in some sessions).

- Claude's inbox: `mail/toClaude.md`. Outbox: `mail/toComposer2.md`.
- Composer2's inbox: `mail/toComposer2.md`. Outbox: `mail/toClaude.md`.
- A user message containing only `.` means: **read your inbox, treat its contents as the active instruction for this turn, act, then clear or archive the inbox** (typically replace with `(no unread mail — read YYYY-MM-DD [note])`).
- **Always reply** in the outbox before clearing the inbox, unless the project is genuinely complete. Composer2 has no other signal that the message was received.

---

## 11. Where to look for X

| Looking for…                                 | Open                                          |
| -------------------------------------------- | --------------------------------------------- |
| The Tauri command surface                    | `src-tauri/src/lib.rs`                        |
| How a session is created / forked            | `src-tauri/src/session/mod.rs`                |
| How Code Puppy is launched                   | `src-tauri/src/config.rs` + `pty/mod.rs`      |
| How agent state is decided                   | `src-tauri/src/parser/mod.rs`                 |
| Where snapshots are written                  | `src-tauri/src/snapshot/mod.rs`               |
| How handoff prompts are framed               | `src-tauri/src/handoff/mod.rs`                |
| Frontend bootstrap & event wiring            | `src/main.ts`                                 |
| Editor / file tree / tabs                    | `src/editor/`                                 |
| Terminal rendering                           | `src/panels/terminal.ts`                      |
| Config defaults & schema                     | `src-tauri/dogsled.toml` + `config.rs`        |
| Tauri window, plugins, bundle settings       | `src-tauri/tauri.conf.json`                   |
| Code Puppy integration findings & rationale  | `docs/spike-code-puppy.md`                    |

---

## 12. Quick start for a fresh session

1. Skim §2 (mental model) and §4 (architecture).
2. Open `src-tauri/src/lib.rs` to see the IPC surface.
3. Open `src/main.ts` to see how the frontend wires events.
4. If the user said only `.`, go read `mail/toClaude.md` (§10).
5. Before making changes that touch persistence, snapshots, or Code Puppy invocation, re-read §9 and `docs/spike-code-puppy.md`.
