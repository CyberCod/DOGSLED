import * as monaco from "monaco-editor";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { showContextMenu } from "./context-menu";

export interface EditorApi {
  setWorkspace: (root: string) => void;
  getWorkspace: () => string | null;
  openFile: (path: string) => Promise<void>;
  getActivePath: () => string | null;
  isDirty: (path: string) => boolean;
  getOpenPaths: () => string[];
  saveActive: () => Promise<boolean>;
  saveActiveAs: () => Promise<void>;
  getSelectionOrActive: () => string;
  showConflict: (ev: { path: string; disk_content: string }) => void;
  onExternalChange: (ev: { path: string; kind: string }) => Promise<void>;
  closeTab: (path: string) => void;
  closeAllTabs: () => void;
  closeOtherTabs: (keepPath: string) => void;
  closeTabsToRight: (path: string) => void;
  renamePath: (oldPath: string, newPath: string) => void;
  revealInTree: (path: string) => void;
  setRevealHandler: (fn: (path: string) => void) => void;
  flashStatus: (msg: string) => void;
}

export async function initEditor(): Promise<EditorApi> {
  const root = document.getElementById("monaco-root")!;
  const tabsEl = document.getElementById("file-tabs")!;
  const status = document.getElementById("status-bar")!;
  const conflictEl = document.getElementById("conflict-banner")!;

  const editor = monaco.editor.create(root, {
    value: "",
    language: "plaintext",
    theme: "vs-dark",
    automaticLayout: true,
    minimap: { enabled: false },
  });

  let workspaceRoot: string | null = null;
  let activePath: string | null = null;
  const dirty = new Set<string>();
  const models = new Map<string, monaco.editor.ITextModel>();
  let tabOrder: string[] = [];
  let revealHandler: ((path: string) => void) | null = null;

  editor.onDidChangeModelContent(() => {
    if (!activePath) return;
    if (!dirty.has(activePath)) {
      dirty.add(activePath);
      invoke("mark_file_dirty", { path: activePath }).catch(() => {});
      renderTabs();
    }
    status.textContent = `${activePath} • modified`;
  });

  async function openFile(path: string) {
    const norm = normalizePath(path);
    let model = models.get(norm);
    if (!model) {
      const content = await invoke<string>("read_file", { path: norm });
      const ext = norm.split(".").pop() ?? "";
      model = monaco.editor.createModel(content, languageForExt(ext));
      models.set(norm, model);
      tabOrder.push(norm);
    } else if (!tabOrder.includes(norm)) {
      tabOrder.push(norm);
    }
    activePath = norm;
    editor.setModel(model);
    status.textContent = norm + (dirty.has(norm) ? " • modified" : "");
    renderTabs();
    revealHandler?.(norm);
  }

  /** Open agent/user disk changes: focus existing tab or open new; reload unless dirty. */
  async function focusOrOpen(path: string, reload: boolean) {
    const norm = normalizePath(path);
    const model = models.get(norm);
    if (model) {
      if (reload && !dirty.has(norm)) {
        const content = await invoke<string>("read_file", { path: norm });
        model.setValue(content);
      }
      activePath = norm;
      editor.setModel(model);
      status.textContent = norm + (dirty.has(norm) ? " • modified" : "");
      renderTabs();
      revealHandler?.(norm);
      return;
    }
    await openFile(norm);
  }

  function pickNextTab(closed: string): string | null {
    const idx = tabOrder.indexOf(closed);
    if (idx > 0) return tabOrder[idx - 1];
    if (tabOrder.length > 1) return tabOrder[1];
    return null;
  }

  function closeTab(path: string) {
    const norm = normalizePath(path);
    const model = models.get(norm);
    if (model) model.dispose();
    models.delete(norm);
    dirty.delete(norm);
    tabOrder = tabOrder.filter((p) => p !== norm);
    if (activePath === norm) {
      const next = pickNextTab(norm);
      activePath = null;
      if (next) {
        openFile(next).catch(console.error);
      } else {
        editor.setModel(monaco.editor.createModel("", "plaintext"));
        status.textContent = "No file open";
      }
    }
    renderTabs();
  }

  function closeAllTabs() {
    for (const p of [...tabOrder]) closeTab(p);
  }

  function closeOtherTabs(keepPath: string) {
    const keep = normalizePath(keepPath);
    for (const p of [...tabOrder]) {
      if (p !== keep) closeTab(p);
    }
  }

  function closeTabsToRight(path: string) {
    const norm = normalizePath(path);
    const idx = tabOrder.indexOf(norm);
    if (idx < 0) return;
    for (const p of tabOrder.slice(idx + 1)) closeTab(p);
  }

  function renamePath(oldPath: string, newPath: string) {
    const oldNorm = normalizePath(oldPath);
    const newNorm = normalizePath(newPath);
    const model = models.get(oldNorm);
    if (model) {
      models.delete(oldNorm);
      models.set(newNorm, model);
      const ext = newNorm.split(".").pop() ?? "";
      monaco.editor.setModelLanguage(model, languageForExt(ext));
    }
    if (dirty.has(oldNorm)) {
      dirty.delete(oldNorm);
      dirty.add(newNorm);
    }
    tabOrder = tabOrder.map((p) => (p === oldNorm ? newNorm : p));
    if (activePath === oldNorm) activePath = newNorm;
    renderTabs();
    if (activePath === newNorm) status.textContent = newNorm + (dirty.has(newNorm) ? " • modified" : "");
  }

  function renderTabs() {
    tabsEl.innerHTML = "";
    const closeAll = document.createElement("button");
    closeAll.type = "button";
    closeAll.className = "tab-close-all";
    closeAll.title = "Close all tabs";
    closeAll.textContent = "×";
    closeAll.addEventListener("click", () => closeAllTabs());

    const tabList = document.createElement("div");
    tabList.className = "tab-list";
    tabList.addEventListener("wheel", (e) => {
      if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
        e.preventDefault();
        tabList.scrollLeft += e.deltaY;
      }
    });

    for (const path of tabOrder) {
      if (!models.has(path)) continue;
      const tab = document.createElement("div");
      tab.className = "tab" + (path === activePath ? " active" : "");

      const label = document.createElement("span");
      label.className = "tab-label";
      label.textContent = (path.split(/[/\\]/).pop() ?? path) + (dirty.has(path) ? " •" : "");
      label.title = path;
      label.addEventListener("click", () => openFile(path));
      label.addEventListener("auxclick", (e) => {
        if (e.button === 1) {
          e.preventDefault();
          closeTab(path);
        }
      });

      const close = document.createElement("span");
      close.className = "tab-close";
      close.textContent = "×";
      close.title = "Close";
      close.addEventListener("click", (e) => {
        e.stopPropagation();
        closeTab(path);
      });

      tab.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        showContextMenu(e.clientX, e.clientY, [
          { label: "Close", action: () => closeTab(path) },
          { label: "Close Others", action: () => closeOtherTabs(path) },
          { label: "Close to the Right", action: () => closeTabsToRight(path) },
          { label: "Close All", action: () => closeAllTabs() },
          { label: "Copy Relative Path", action: () => navigator.clipboard.writeText(path) },
          {
            label: "Reveal in File Tree",
            action: () => revealHandler?.(path),
          },
        ]);
      });

      tab.append(label, close);
      tabList.append(tab);
    }

    tabsEl.append(tabList, closeAll);
  }

  async function saveActive(): Promise<boolean> {
    if (!activePath) return false;
    await invoke("write_file", { path: activePath, content: editor.getValue() });
    dirty.delete(activePath);
    status.textContent = `${activePath} • saved`;
    renderTabs();
    return true;
  }

  function flashStatus(msg: string) {
    status.textContent = msg;
    setTimeout(() => {
      if (activePath) {
        status.textContent = activePath + (dirty.has(activePath) ? " • modified" : "");
      }
    }, 1500);
  }

  const api: EditorApi = {
    setWorkspace(root) {
      workspaceRoot = root;
      for (const m of models.values()) m.dispose();
      models.clear();
      dirty.clear();
      tabOrder = [];
      activePath = null;
      editor.setModel(monaco.editor.createModel("", "plaintext"));
      status.textContent = "No file open";
      renderTabs();
    },
    getWorkspace: () => workspaceRoot,
    openFile,
    getActivePath: () => activePath,
    isDirty: (p) => dirty.has(normalizePath(p)),
    getOpenPaths: () => [...tabOrder],
    saveActive,
    async saveActiveAs() {
      if (!activePath && !editor.getModel()?.getValue()) return;
      const chosen = await save({
        defaultPath: activePath ?? "untitled.txt",
      });
      if (!chosen || typeof chosen !== "string") return;
      const content = editor.getValue();
      const normWs = workspaceRoot?.replace(/\\/g, "/").toLowerCase();
      const normChosen = chosen.replace(/\\/g, "/");
      const inside =
        normWs &&
        normChosen.toLowerCase().startsWith(normWs.endsWith("/") ? normWs : normWs + "/");
      if (inside && workspaceRoot) {
        const rel = normChosen.slice(workspaceRoot.replace(/\\/g, "/").length).replace(/^\//, "");
        await invoke("write_file", { path: rel, content });
        dirty.delete(activePath ?? "");
        await openFile(rel);
        flashStatus(`${rel} • saved`);
      } else {
        await invoke("write_file", { path: chosen, content });
        flashStatus(`Saved to ${chosen}`);
      }
    },
    getSelectionOrActive() {
      const model = editor.getModel();
      if (!model) return "";
      const sel = editor.getSelection();
      if (sel) {
        const text = model.getValueInRange(sel);
        if (text.trim()) return text;
      }
      return model.getValue();
    },
    showConflict(ev) {
      const conflictPath = normalizePath(ev.path);
      focusOrOpen(conflictPath, false).catch(() => {
        openFile(conflictPath).catch(() => {});
      });
      conflictEl.className = "conflict-banner";
      conflictEl.innerHTML = `
        <span>${ev.path} changed on disk.</span>
        <button data-act="reload">Reload</button>
        <button data-act="keep">Keep editing</button>
        <button data-act="save-reload">Save then reload</button>
      `;
      conflictEl.querySelectorAll("button").forEach((btn) => {
        btn.addEventListener("click", async () => {
          const act = (btn as HTMLButtonElement).dataset.act;
          try {
            if (act === "reload") {
              const content = await invoke<string>("read_file", { path: ev.path });
              const model = models.get(ev.path);
              if (model) model.setValue(content);
              dirty.delete(ev.path);
              renderTabs();
            } else if (act === "keep") {
              status.textContent = `${ev.path} • conflict (keeping buffer)`;
            } else if (act === "save-reload" && activePath === ev.path) {
              await invoke("write_file", { path: ev.path, content: editor.getValue() });
              const content = await invoke<string>("read_file", { path: ev.path });
              const model = models.get(ev.path);
              if (model) model.setValue(content);
              dirty.delete(ev.path);
              renderTabs();
            }
          } catch (e) {
            console.error(e);
          }
          conflictEl.innerHTML = "";
          conflictEl.className = "";
        });
      });
    },
    async onExternalChange(ev) {
      const path = normalizePath(ev.path);
      if (ev.kind === "delete") {
        if (models.has(path)) {
          closeTab(path);
          if (!activePath) status.textContent = `${path} (deleted)`;
        }
        return;
      }
      if (ev.kind === "create" || ev.kind === "modify" || ev.kind === "rename") {
        try {
          await focusOrOpen(path, true);
        } catch {
          // e.g. directory created — tree refresh handles it
        }
      }
    },
    closeTab,
    closeAllTabs,
    closeOtherTabs,
    closeTabsToRight,
    renamePath,
    revealInTree(path) {
      revealHandler?.(normalizePath(path));
    },
    setRevealHandler(fn) {
      revealHandler = fn;
    },
    flashStatus,
  };

  return api;
}

export function normalizePath(p: string): string {
  return p.replace(/\\/g, "/");
}

function languageForExt(ext: string): string {
  const map: Record<string, string> = {
    ts: "typescript",
    tsx: "typescript",
    js: "javascript",
    jsx: "javascript",
    json: "json",
    md: "markdown",
    rs: "rust",
    py: "python",
    html: "html",
    css: "css",
    toml: "ini",
    yaml: "yaml",
    yml: "yaml",
  };
  return map[ext.toLowerCase()] ?? "plaintext";
}
