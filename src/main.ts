import "./styles.css";
import { initEditor } from "./editor/monaco";
import {
  createFileTree,
  renderFileTreeHeader,
  setFileTreeWorkspace,
  type FileTreeApi,
} from "./editor/filetree";
import { initToolbar, wireHandoff } from "./editor/toolbar";
import { initSplitters } from "./layout/splitters";
import { loadPanelPersonas, personaFor } from "./panels/personas";
import { initPanel } from "./panels/terminal";
import { initSessions, openSessionExplicit } from "./sessions/dropdown";
import { registerShortcuts } from "./shortcuts";
import { open } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

function buildLayout() {
  const app = document.querySelector<HTMLDivElement>("#app")!;
  app.innerHTML = `
    <div class="layout">
      <div class="panel" id="panel-left">
        <div class="panel-header" id="header-left"></div>
        <div class="terminal-host" id="term-left"></div>
        <div class="terminal-input">
          <input id="input-left" placeholder="Send to left dog…" />
          <button id="send-left">Send</button>
        </div>
      </div>
      <div class="splitter" id="split-left" title="Drag to resize"></div>
      <div class="editor-panel">
        <div class="editor-toolbar editor-toolbar-row">
          <button id="pick-workspace">Open workspace…</button>
          <span class="workspace-path" id="workspace-path">No workspace</span>
        </div>
        <div class="editor-toolbar editor-toolbar-actions">
          <button id="btn-new-file" disabled title="New file (Ctrl+N)">New File</button>
          <button id="btn-new-folder" disabled title="New folder (Ctrl+Shift+N)">New Folder</button>
          <span class="toolbar-divider"></span>
          <button id="btn-save" disabled title="Save (Ctrl+S)">Save</button>
          <button id="btn-save-as" disabled title="Save As (Ctrl+Shift+S)">Save As…</button>
          <span class="toolbar-spacer"></span>
          <button id="handoff-left" disabled title="Send selection to RIGHT">→ RIGHT</button>
          <button id="handoff-right" disabled title="Send selection to LEFT">← LEFT</button>
        </div>
        <div class="editor-body">
          <div class="file-tree-panel">
            <div class="file-tree-header" id="file-tree-header"></div>
            <div class="file-tree" id="file-tree">
              <div class="file-tree-empty">Pick a workspace to begin.</div>
            </div>
          </div>
          <div class="tree-splitter" id="tree-splitter" title="Drag to resize"></div>
          <div class="editor-main">
            <div class="editor-tabs" id="file-tabs"></div>
            <div id="conflict-banner"></div>
            <div id="monaco-root"></div>
            <div class="status-bar" id="status-bar">No file open</div>
          </div>
        </div>
      </div>
      <div class="splitter" id="split-right" title="Drag to resize"></div>
      <div class="panel" id="panel-right">
        <div class="panel-header" id="header-right"></div>
        <div class="terminal-host" id="term-right"></div>
        <div class="terminal-input">
          <input id="input-right" placeholder="Send to right dog…" />
          <button id="send-right">Send</button>
        </div>
      </div>
    </div>
  `;
}

let fileTree: FileTreeApi | null = null;

function treeProxy(): FileTreeApi {
  return {
    refresh: async () => {
      await fileTree?.refresh();
    },
    getSelectedFolder: () => fileTree?.getSelectedFolder() ?? "",
    getSelection: () => fileTree?.getSelection() ?? null,
    revealInTree: (p) => fileTree?.revealInTree(p),
    deleteSelected: async () => {
      await fileTree?.deleteSelected();
    },
    renameSelected: () => fileTree?.renameSelected(),
    newFile: async (p) => {
      await fileTree?.newFile(p);
    },
    newFolder: async (p) => {
      await fileTree?.newFolder(p);
    },
  };
}

async function startWorkspace(path: string, editor: Awaited<ReturnType<typeof initEditor>>) {
  await invoke("set_workspace", { path });
  document.getElementById("workspace-path")!.textContent = path;
  setFileTreeWorkspace(path);
  editor.setWorkspace(path);

  fileTree = createFileTree(editor, (rel) => editor.openFile(rel));
  editor.setRevealHandler((p) => fileTree?.revealInTree(p));
  await fileTree.refresh();
  renderFileTreeHeader(fileTree, true);

  const left = await invoke<{ id: string }>("create_session", {
    title: personaFor("left").name,
  });
  const right = await invoke<{ id: string }>("create_session", {
    title: personaFor("right").name,
  });
  await openSessionExplicit("left", left.id);
  await openSessionExplicit("right", right.id);
}

async function main() {
  buildLayout();
  await loadPanelPersonas();
  initSplitters();
  const editor = await initEditor();
  const tree = treeProxy();
  const toolbar = initToolbar(editor, tree);
  wireHandoff(editor);

  initPanel("left", "term-left", "input-left", "send-left");
  initPanel("right", "term-right", "input-right", "send-right");
  await initSessions("left", "header-left");
  await initSessions("right", "header-right");

  document.querySelector("#pick-workspace")!.addEventListener("click", async () => {
    const selected = await open({ directory: true, multiple: false });
    if (selected && typeof selected === "string") {
      await startWorkspace(selected, editor);
      toolbar.setEnabled(true);
    }
  });

  registerShortcuts(editor, tree);

  await listen<{ path: string; disk_content: string }>("file-conflict", (ev) => {
    editor.showConflict(ev.payload);
  });

  await listen<{ path: string; kind: string; old_path?: string }>("file-changed", async (ev) => {
    const { kind } = ev.payload;
    if (kind === "create" || kind === "delete" || kind === "rename") {
      await fileTree?.refresh();
    }
    await editor.onExternalChange(ev.payload);
  });

  await listen<{ panel: string; session_id: string; state: string }>(
    "agent-state-changed",
    async (ev) => {
      if (ev.payload.state === "AgentTurnComplete" || ev.payload.state === "Done") {
        await invoke("record_agent_step", {
          session_id: ev.payload.session_id,
          kind: "AgentTurnComplete",
          transcript_end: 0,
        }).catch(() => {});
      }
    },
  );
}

main().catch(console.error);
