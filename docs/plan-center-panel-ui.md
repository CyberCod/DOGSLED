# Center Panel UI Upgrade Plan

**Status:** Implemented (2026-06-10)  
**Author:** Bear (LEFT panel, code-puppy-6ea525)  
**Review:** Claude, 2026-06-10  
**Date:** 2026-06-10

## Problem

The center editor panel is missing basic code-editor affordances. Currently it only has:
- Open workspace button
- Handoff buttons (→ RIGHT, ← LEFT)
- File tree (expand/collapse, click-to-open)
- Monaco editor with tabs + Ctrl+S save
- Conflict banner + status bar

Users expect toolbar buttons for Save, Save As, New File, New Folder, Delete,
Rename, and right-click context menus on the file tree and tabs.

---

## Pre-implementation decisions (must resolve before Phase 1)

These were raised in review and are **binding** for implementation.

### 1. Dirty state is dual — rename/delete must sync Rust + TS

Dirty paths live in **both** `FileService.dirty_buffers` (Rust) and `monaco.ts` (`dirty` Set, `models` Map, `activePath`, tabs). `rename_path` must:

- **Rust:** remap `dirty_buffers` key (`old` → `new`)
- **TS:** add `EditorApi.renamePath(old, new)` — remap `models`, update `activePath`, re-render tabs; call from rename flow before tree refresh

Tab close on delete is **frontend-only** (Rust cannot close Monaco tabs).

### 2. Delete while dirty

If the open tab is dirty, **block delete** until the user saves or discards via confirm:

`"Delete {path}? Unsaved changes will be lost."` → Discard & delete / Cancel.

Do not silently close dirty tabs.

### 3. Watcher round-trip after self-mutations

Toolbar/tree ops trigger `notify` ~300ms later. **Chosen approach:** short-lived `self_mutation_paths: HashSet` in `FileService`; suppress `file-changed` emit for paths we just touched (TTL ~500ms). Explicit tree refresh after each mutation remains the primary UI update.

### 4. Watcher event kind

Current `file-changed` is path-only. **Extend payload:**

```json
{ "path": "src/foo.ts", "kind": "create" | "modify" | "delete" | "rename", "old_path": "..." }
```

(`old_path` only for rename.) Frontend uses `kind` for tree refresh vs buffer reload. Phase 5 auto-refresh depends on this — do not treat creates/deletes as content modifies.

### 5. Externally deleted open file

Fix existing bug in same PR: `onExternalChange` / `read_file` failure on `activePath` → close tab, status `"deleted"`, `.catch` on all reload paths.

### 6. Path traversal guard (all file ops)

Add shared `resolve_in_workspace(root, rel) -> Result<PathBuf>` used by **existing** `read_file`/`write_file` **and** new commands:

- Reject `..` segments and absolute paths in `rel`
- For existing paths: `canonicalize` and verify `starts_with(workspace_canonical)`
- For create: canonicalize **parent** dir after `create_dir_all`

---

## Acknowledged (should-resolve, may defer detail)

- **Snapshots:** User create/delete/rename does **not** call `record_agent_step`. Mutations roll into the next agent-turn snapshot only.
- **Tree selection:** New single-select state in `filetree.ts` (today: expand/collapse + click-to-open only). Required for F2/Delete shortcuts and “new file in selected folder.”
- **Rename + language:** On rename, `monaco.editor.setModelLanguage(model, languageForExt(newExt))` or dispose/recreate model.
- **Tab order:** Add `tabOrder: string[]` so Close Others / Close to Right pick the kept tab predictably (not `Map.keys().next()`).

---

## Phase 1: Backend Commands (Rust)

New Tauri commands in `lib.rs` backed by new methods on `FileService`:

| Command | Signature | Notes |
|---------|-----------|-------|
| `create_new_file` | `(path: String) → ()` | Creates empty file + parent dirs. Errors if exists. |
| `create_folder` | `(path: String) → ()` | `fs::create_dir_all` relative to workspace root. |
| `delete_path` | `(path: String) → ()` | Deletes file or folder (recursive). Frontend closes tab after success. |
| `rename_path` | `(old: String, new: String) → ()` | Renames; remaps `dirty_buffers`. Frontend calls `EditorApi.renamePath`. |
| `get_workspace_files` | *(already exists)* | Re-call after mutations to refresh the tree. |
| `write_file` | *(already exists)* | Reuse for Save. For Save As, write to new path + reopen. |

### FileService additions (`src-tauri/src/files/mod.rs`)

```rust
pub fn create_new_file(&self, rel: &str) -> Result<()>
pub fn create_folder(&self, rel: &str) -> Result<()>
pub fn delete_path(&self, rel: &str) -> Result<()>
pub fn rename_path(&self, old_rel: &str, new_rel: &str) -> Result<()>
```

All four are workspace-relative, use `resolve_in_workspace` (see §Pre-implementation),
and are synchronous. `FileService` gains `suppress_watcher_for(path)` for self-mutations.

---

## Phase 2: Editor Toolbar Upgrade (`src/main.ts` + new `src/editor/toolbar.ts`)

Extract toolbar into its own module to keep `main.ts` clean.

### New toolbar layout (left to right):

```
[ Open workspace… ] <workspace-path>
──────────────────────────────────────────────
[  New File ] [  New Folder ] | [  Save ] [  Save As… ] | [ → RIGHT ] [ ← LEFT ]
```

**Buttons and behavior:**

| Button | Shortcut | Action |
|--------|----------|--------|
| **New File** | Ctrl+N | Prompt for filename → `create_new_file` → refresh tree → open in editor |
| **New Folder** | Ctrl+Shift+N | Prompt for folder name → `create_folder` → refresh tree |
| **Save** | Ctrl+S | `write_file` active tab → clear dirty | *(already works, just add button)* |
| **Save As…** | Ctrl+Shift+S | Tauri `save()` dialog → `write_file` → if inside workspace, open tab; if outside, one-shot write only (no tab) |
| **→ RIGHT** | — | *(existing)* handoff selection to right panel |
| **← LEFT** | — | *(existing)* handoff selection to left panel |

### Implementation notes:
- `toolbar.ts` exports `initToolbar(editor: EditorApi)` returning button references
- Toolbar buttons disabled until workspace is set (like handoff buttons already are)
- Save button shows visual feedback (brief "Saved " flash on status bar)
- New File prompt pre-fills with **selected tree folder** (requires tree selection state) or workspace root
- Save As uses `@tauri-apps/plugin-dialog` `save()` function

---

## Phase 3: File Tree Context Menu (`src/editor/context-menu.ts`)

New module: a lightweight custom context menu (no npm dependency).

### On right-click file:
- **Rename** → inline rename input in tree
- **Delete** → dirty check → `dialog.ask` confirm → `delete_path` → refresh tree → `editor.closeTab(path)`
- **Copy Relative Path** → clipboard
- **Copy Absolute Path** → clipboard

### On right-click folder:
- **New File Here…** → prompt → `create_new_file` with folder prefix → refresh + open
- **New Folder Here…** → prompt → `create_folder` with folder prefix → refresh
- **Rename** → inline rename
- **Delete** → confirm → `delete_path` (recursive) → refresh → close affected tabs

### On right-click empty tree area:
- **New File…** → prompt → creates at workspace root
- **New Folder…** → prompt → creates at workspace root
- **Refresh** → re-fetch `get_workspace_files` → rebuild tree

### Implementation notes:
- Single `<div class="context-menu">` appended to body, shown on right-click, hidden on blur/click-away/Escape
- Position: `{ top: e.clientY, left: e.clientX }` clamped to viewport
- `context-menu.ts` exports `showContextMenu(x, y, items[])` — generic, reusable
- Each item: `{ label, icon?, shortcut?, action, disabled? }`
- CSS: dark theme matching existing palette

---

## Phase 4: Tab Bar Enhancements (`src/editor/monaco.ts`)

### Tab context menu (right-click on tab):
- **Close** → close this tab
- **Close Others** → close all except this
- **Close All** → close every tab
- **Close to the Right** → close tabs to the right
- **Copy Relative Path** → clipboard
- **Reveal in File Tree** → scroll tree + highlight

### Tab bar extras:
- **Close All** button (×) at the right edge of tab bar
- Middle-click to close a tab
- Tab overflow: horizontal scroll with mouse wheel

### EditorApi additions:
```typescript
closeTab(path: string): void
closeAllTabs(): void
closeOtherTabs(keepPath: string): void
closeTabsToRight(path: string): void
renamePath(old: string, new: string): void
revealInTree(path: string): void  // expand ancestors; normalize / vs \ on Windows
```
Tab bar wheel-scroll: `preventDefault` on tab bar only. Middle-click to close.

---

## Phase 5: File Tree Refresh + Tree Actions Header

Add a small icon bar above the file tree:

```
FILES                    [+] [+] [↻]
─────────────────────────────────────────
▾ src/
  · main.ts
  ...
```

| Icon | Action |
|------|--------|
| `+` | New File at workspace root (or selected folder) |
| `+` | New Folder at workspace root (or selected folder) |
| `↻` | Refresh file tree (`get_workspace_files` → rebuild) |

On `file-changed` with `kind: create|delete|rename` → re-fetch `get_workspace_files` and rebuild tree (idempotent; self-mutations suppressed server-side). `modify` → existing buffer reload / conflict logic only.

---

## Phase 6: Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| Ctrl+S | Save |
| Ctrl+Shift+S | Save As |
| Ctrl+N | New File |
| Ctrl+Shift+N | New Folder |
| Delete (tree focused) | Delete selected tree item |
| F2 (tree focused) | Rename selected tree item |
| Ctrl+W | Close active tab *(test in Tauri webview — may need `preventDefault` to avoid closing window)* |
| Ctrl+Shift+W | Close all tabs |

Register via a central `src/shortcuts.ts` module that delegates to toolbar/tree/editor actions.

---

## File Changes Summary

### New files:
| File | Purpose |
|------|---------|
| `src/editor/toolbar.ts` | Toolbar buttons + wiring |
| `src/editor/context-menu.ts` | Generic context menu component |
| `src/shortcuts.ts` | Central keyboard shortcut handler |

### Modified files:
| File | Changes |
|------|---------|
| `src/main.ts` | Import toolbar, shortcuts; simplify buildLayout toolbar HTML |
| `src/editor/monaco.ts` | EditorApi: closeTab, renamePath, tabOrder, deleted-file handling |
| `src/editor/filetree.ts` | Selection state, context menu hooks, tree header, inline rename |
| `src-tauri/src/files/mod.rs` | 4 new methods + `resolve_in_workspace` + event kind + self-mutation suppress |
| `src/styles.css` | Context menu styles, toolbar button styles, tree header styles |
| `src-tauri/src/lib.rs` | Register 4 new commands |

### Not changed:
- `run.bat` — already up to date 
- Backend snapshot/session/pty/parser — not touched

---

## Priority Order

1. **Phase 1** (backend) — unblocks everything else, ~30min
2. **Phase 2** (toolbar) — highest user-visible impact, ~45min
3. **Phase 3** (context menu + tree selection) — ~2hr
4. **Phase 5** (tree header) — ~30min
5. **Phase 4** (tab enhancements) — ~1hr
6. **Phase 6** (shortcuts) — weave in during 2–4

**Estimated total: ~6 hours** (review calibration; Phase 3 is the long pole).

---

## Open Questions — resolved

1. **Delete confirm** — native `dialog.ask()` ✓
2. **Save As outside workspace** — allowed; **one-shot write, no tab** if outside root ✓
3. **Inline rename** — `<input>` swap; **blur without Enter = cancel** ✓
