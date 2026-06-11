# Code Puppy Spike — Phase 0

**Pinned version:** `0.0.550`  
**Date:** 2026-06-08  
**Install (official):** `uv tool install code-puppy==0.0.550` (persistent) or `uvx code-puppy -i` (ephemeral run). uv is the recommended method per the upstream README.

## 0a. CLI surface

```
code-puppy [-h] [--version] [--interactive] [--prompt PROMPT]
           [--agent AGENT] [--model MODEL] [--resume PATH] [command ...]
```

| Flag | Meaning |
|------|---------|
| `-p`, `--prompt` | **Headless one-shot** — execute prompt and exit |
| `-i`, `--interactive` | Interactive TUI (also default when no `-p`) |
| `-r`, `--resume PATH` | Load `.pkl` session history into agent |
| `-a`, `--agent` | Agent name |
| `-m`, `--model` | Model id |

**Headless verdict:** `-p` exists. Dogsled still uses **PTY for interactive panels** (primary UX). One-shot `-p` is not a substitute for dual-panel coordinated work.

## 0b. Fork continuity strategy

### On-disk session store (native)

Code Puppy persists conversation history as **pickle files**:

| Location | Purpose |
|----------|---------|
| `~/.code_puppy/cache/autosaves/{name}.pkl` | Auto-save during interactive sessions |
| `~/.code_puppy/contexts/{name}.pkl` | User-saved contexts |
| `~/.code_puppy/subagent_sessions/{id}.pkl` | Sub-agent sessions |

`--resume PATH` calls `load_session()` and `agent.set_message_history(history)` — **real model context restore**.

### PTY byte replay

Replaying captured PTY output into a fresh process **only paints the terminal**. It does **not** restore agent memory. E2E test: without `--resume`, a fresh process cannot answer questions about prior conversation decisions.

### Dogsled v1 fork behavior

| Operation | Behavior |
|-----------|----------|
| **Continue** | Reattach PTY or spawn with `--resume {session.pkl}` |
| **Fork** | Copy `.pkl` to Dogsled-managed path at `fork_point`; child spawns with `--resume {child.pkl}`; workspace restored to fork-point snapshot |
| **TranscriptStore** | Audit/display only — not a continuity mechanism |

Dogsled maps each `Session` to a `cp_session_pkl` path under app data. On fork, copy parent pkl at fork boundary.

## 0c. TUI / VT behavior

- Interactive mode uses Rich + termflow TUI with alt-screen redraws.
- State detection: Rust `vt100` screen model (see `fixtures/`).
- **Bracketed paste:** Use `\x1b[200~` … `\x1b[201~` for multi-line PTY input (standard xterm; CP uses prompt_toolkit).

## 0d. Exit / error signals

| Signal | Detection |
|--------|-----------|
| Process exit | Non-zero exit code → `Errored` |
| Waiting for input | Screen shows prompt/`>` at bottom row (marker-tuned) |
| Running | Spinner/active tool output regions |
| Done | Idle prompt after turn complete |

## Parser event contract

```json
{
  "event": "agent-state-changed",
  "panel": "left" | "right",
  "session_id": "uuid",
  "state": "Running" | "WaitingForInput" | "Done" | "Errored",
  "previous_state": "...",
  "timestamp": "ISO8601"
}
```

PTY output to frontend (batched):

```json
{
  "event": "pty-output",
  "panel": "left" | "right",
  "data": "base64"
}
```

## Bracketed paste verdict

**Supported.** Dogsled wraps multi-line handoff prompts in `\x1b[200~` + content + `\x1b[201~`.
