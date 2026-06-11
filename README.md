# Dogsled

Dual-model coding workspace: two Code Puppy sessions flanking a Monaco editor.

## Prerequisites

- Rust 1.77+
- Node.js 22+
- Python 3.11+ with `code-puppy==0.0.550` (`pip install code-puppy==0.0.550`)
- OpenRouter API key (configure in Code Puppy / environment)

## Platforms

**v1:** Windows + Linux. macOS unsupported.

**Instance model:** one workspace per app window. Renaming/moving the workspace folder orphans snapshot history.

## Development

```bash
npm install
npm run tauri:dev
```

Or on Windows: `run.bat`

## Build

```bash
npm run tauri:build
```

## Architecture

- **Left / Right:** xterm.js + Code Puppy over PTY
- **Center:** Monaco editor with file sync
- **Snapshots:** shadow git in app data (`git2`, separate from project `.git`)
- **Sessions:** shared pool with continue/fork; fork uses `--resume` on copied `.pkl` when available

See [docs/spike-code-puppy.md](docs/spike-code-puppy.md) for Code Puppy integration findings.
