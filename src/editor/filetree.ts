import { invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import type { EditorApi } from "./monaco";
import { normalizePath } from "./monaco";
import { showContextMenu } from "./context-menu";

interface TreeNode {
  name: string;
  rel: string;
  isDir: boolean;
  children: Map<string, TreeNode>;
}

export interface FileTreeApi {
  refresh: () => Promise<void>;
  getSelectedFolder: () => string;
  getSelection: () => { rel: string; isDir: boolean } | null;
  revealInTree: (path: string) => void;
  deleteSelected: () => Promise<void>;
  renameSelected: () => void;
  newFile: (prefix?: string) => Promise<void>;
  newFolder: (prefix?: string) => Promise<void>;
}

const expanded = new Set<string>();
let selected: { rel: string; isDir: boolean } | null = null;
let editorRef: EditorApi | null = null;
let workspacePath = "";
let onOpenFile: ((rel: string) => void) | null = null;
let hostEl: HTMLElement | null = null;

function buildTree(files: string[]): TreeNode {
  const root: TreeNode = { name: "", rel: "", isDir: true, children: new Map() };
  for (const f of files) {
    const parts = normalizePath(f).split("/");
    let node = root;
    let acc = "";
    for (let i = 0; i < parts.length; i++) {
      const part = parts[i];
      acc = acc ? `${acc}/${part}` : part;
      const isLast = i === parts.length - 1;
      let child = node.children.get(part);
      if (!child) {
        child = { name: part, rel: acc, isDir: !isLast, children: new Map() };
        node.children.set(part, child);
      }
      node = child;
    }
  }
  return root;
}

function sortChildren(node: TreeNode): TreeNode[] {
  const arr = Array.from(node.children.values());
  arr.sort((a, b) => {
    if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
    return a.name.localeCompare(b.name);
  });
  return arr;
}

function joinPath(prefix: string, name: string): string {
  const n = name.replace(/\\/g, "/").replace(/^\//, "");
  if (!prefix) return n;
  return `${prefix.replace(/\/$/, "")}/${n}`;
}

function selectItem(rel: string, isDir: boolean) {
  selected = { rel: normalizePath(rel), isDir };
  hostEl?.querySelectorAll(".tree-item.selected").forEach((el) => el.classList.remove("selected"));
  const item = hostEl?.querySelector(`[data-rel="${CSS.escape(selected.rel)}"]`);
  item?.classList.add("selected");
}

async function promptName(title: string, defaultValue = ""): Promise<string | null> {
  const v = prompt(title, defaultValue);
  if (v === null) return null;
  const trimmed = v.trim();
  return trimmed || null;
}

async function confirmDelete(path: string, dirty: boolean): Promise<boolean> {
  const msg = dirty
    ? `Delete ${path}? Unsaved changes will be lost.`
    : `Delete ${path}?`;
  return ask(msg, { title: "Delete", kind: "warning" });
}

async function doDelete(rel: string, isDir: boolean, editor: EditorApi) {
  const open = isDir
    ? editor.getOpenPaths().filter((p) => p === rel || p.startsWith(rel + "/"))
    : editor.getOpenPaths().filter((p) => p === rel);
  const anyDirty = open.some((p) => editor.isDirty(p));
  const ok = await confirmDelete(rel, anyDirty);
  if (!ok) return;
  await invoke("delete_path", { path: rel });
  for (const p of editor.getOpenPaths()) {
    if (p === rel || (isDir && p.startsWith(rel + "/"))) editor.closeTab(p);
  }
  if (selected?.rel === rel) selected = null;
  await refreshTree();
}

async function doRename(oldRel: string, newName: string, editor: EditorApi) {
  const parent = oldRel.includes("/") ? oldRel.slice(0, oldRel.lastIndexOf("/")) : "";
  const newRel = joinPath(parent, newName);
  if (newRel === oldRel) return;
  await invoke("rename_path", { oldPath: oldRel, newPath: newRel });
  editor.renamePath(oldRel, newRel);
  for (const p of editor.getOpenPaths()) {
    if (p.startsWith(oldRel + "/")) {
      const suffix = p.slice(oldRel.length);
      editor.renamePath(p, newRel + suffix);
    }
  }
  if (selected?.rel === oldRel) selected = { rel: newRel, isDir: selected.isDir };
  await refreshTree();
}

function startInlineRename(li: HTMLElement, rel: string, editor: EditorApi) {
  const label = li.querySelector(".tree-label") as HTMLElement;
  if (!label) return;
  const input = document.createElement("input");
  input.className = "tree-rename-input";
  input.value = rel.split("/").pop() ?? rel;
  label.replaceWith(input);
  input.focus();
  input.select();
  let done = false;
  const finish = async (confirm: boolean) => {
    if (done) return;
    done = true;
    if (confirm) {
      const name = input.value.trim();
      if (name && name !== (rel.split("/").pop() ?? "")) {
        await doRename(rel, name, editor).catch(console.error);
        return;
      }
    }
    await refreshTree();
  };
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") finish(true);
    if (e.key === "Escape") finish(false);
  });
  input.addEventListener("blur", () => finish(false));
}

function renderChildren(
  parent: TreeNode,
  ul: HTMLElement,
  depth: number,
  editor: EditorApi,
) {
  for (const node of sortChildren(parent)) {
    const li = document.createElement("li");
    li.className = "tree-item" + (node.isDir ? " dir" : " file");
    li.dataset.rel = node.rel;
    li.style.paddingLeft = `${depth * 12 + 6}px`;
    if (selected?.rel === node.rel) li.classList.add("selected");

    const icon = document.createElement("span");
    icon.className = "tree-icon";
    icon.textContent = node.isDir ? (expanded.has(node.rel) ? "▾" : "▸") : "·";

    const label = document.createElement("span");
    label.className = "tree-label";
    label.textContent = node.name;
    label.title = node.rel;

    li.append(icon, label);

    if (node.isDir) {
      li.addEventListener("click", (e) => {
        e.stopPropagation();
        selectItem(node.rel, true);
        if (expanded.has(node.rel)) expanded.delete(node.rel);
        else expanded.add(node.rel);
        icon.textContent = expanded.has(node.rel) ? "▾" : "▸";
        const sub = li.nextElementSibling;
        if (sub?.classList.contains("tree-children")) {
          (sub as HTMLElement).style.display = expanded.has(node.rel) ? "" : "none";
        }
      });
    } else {
      li.addEventListener("click", (e) => {
        e.stopPropagation();
        selectItem(node.rel, false);
        onOpenFile?.(node.rel);
        li.classList.add("active");
        ul.querySelectorAll(".tree-item.active").forEach((el) => {
          if (el !== li) el.classList.remove("active");
        });
      });
    }

    li.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      e.stopPropagation();
      selectItem(node.rel, node.isDir);
      const items = node.isDir
        ? [
            {
              label: "New File Here…",
              action: () => apiNewFile(node.rel),
            },
            {
              label: "New Folder Here…",
              action: () => apiNewFolder(node.rel),
            },
            { label: "Rename", action: () => startInlineRename(li, node.rel, editor) },
            { label: "Delete", action: () => doDelete(node.rel, true, editor) },
            {
              label: "Copy Relative Path",
              action: () => navigator.clipboard.writeText(node.rel),
            },
          ]
        : [
            { label: "Rename", action: () => startInlineRename(li, node.rel, editor) },
            { label: "Delete", action: () => doDelete(node.rel, false, editor) },
            {
              label: "Copy Relative Path",
              action: () => navigator.clipboard.writeText(node.rel),
            },
            {
              label: "Copy Absolute Path",
              action: () =>
                navigator.clipboard.writeText(
                  workspacePath.replace(/\\/g, "/") + "/" + node.rel,
                ),
            },
          ];
      showContextMenu(e.clientX, e.clientY, items);
    });

    ul.append(li);

    if (node.isDir && node.children.size > 0) {
      const sub = document.createElement("ul");
      sub.className = "tree-children";
      sub.style.display = expanded.has(node.rel) ? "" : "none";
      renderChildren(node, sub, depth + 1, editor);
      ul.append(sub);
    }
  }
}

let apiNewFile: (prefix?: string) => Promise<void> = async () => {};
let apiNewFolder: (prefix?: string) => Promise<void> = async () => {};

async function refreshTree() {
  if (!hostEl || !editorRef) return;
  const files = await invoke<string[]>("get_workspace_files");
  const tree = buildTree(files);
  expanded.add("");
  hostEl.innerHTML = "";
  const ul = document.createElement("ul");
  ul.className = "tree-root";
  renderChildren(tree, ul, 0, editorRef);
  hostEl.append(ul);
}

export function createFileTree(editor: EditorApi, onOpen: (rel: string) => void): FileTreeApi {
  editorRef = editor;
  onOpenFile = onOpen;
  hostEl = document.getElementById("file-tree");

  const newFile = async (prefix = "") => {
    const name = await promptName("New file name", "untitled.txt");
    if (!name) return;
    let base = prefix;
    if (!base) {
      if (selected?.isDir) base = selected.rel;
      else if (selected) base = parentOf(selected.rel);
    }
    const rel = joinPath(base, name);
    await invoke("create_new_file", { path: rel });
    await refreshTree();
    await editor.openFile(rel);
  };

  const newFolder = async (prefix = "") => {
    const name = await promptName("New folder name", "newfolder");
    if (!name) return;
    const base = prefix || (selected?.isDir ? selected.rel : "");
    const rel = joinPath(base, name);
    await invoke("create_folder", { path: rel });
    expanded.add(rel);
    await refreshTree();
  };

  apiNewFile = newFile;
  apiNewFolder = newFolder;

  if (hostEl) {
    hostEl.addEventListener("contextmenu", (e) => {
      if ((e.target as HTMLElement).closest(".tree-item")) return;
      e.preventDefault();
      showContextMenu(e.clientX, e.clientY, [
        { label: "New File…", action: () => newFile() },
        { label: "New Folder…", action: () => newFolder() },
        { label: "Refresh", action: () => refreshTree() },
      ]);
    });
  }

  const api: FileTreeApi = {
    refresh: refreshTree,
    getSelectedFolder: () => (selected?.isDir ? selected.rel : selected ? parentOf(selected.rel) : ""),
    getSelection: () => selected,
    revealInTree(path) {
      const norm = normalizePath(path);
      const parts = norm.split("/");
      let acc = "";
      for (let i = 0; i < parts.length - 1; i++) {
        acc = acc ? `${acc}/${parts[i]}` : parts[i];
        expanded.add(acc);
      }
      refreshTree().then(() => {
        selectItem(norm, false);
        const item = hostEl?.querySelector(`[data-rel="${CSS.escape(norm)}"]`);
        item?.scrollIntoView({ block: "nearest" });
        item?.classList.add("active");
      });
    },
    deleteSelected: async () => {
      if (!selected || !editorRef) return;
      await doDelete(selected.rel, selected.isDir, editorRef);
    },
    renameSelected: () => {
      if (!selected || !editorRef || !hostEl) return;
      const item = hostEl.querySelector(`[data-rel="${CSS.escape(selected.rel)}"]`) as HTMLElement;
      if (item) startInlineRename(item, selected.rel, editorRef);
    },
    newFile,
    newFolder,
  };

  return api;
}

function parentOf(rel: string): string {
  const i = rel.lastIndexOf("/");
  return i >= 0 ? rel.slice(0, i) : "";
}

export function renderFileTreeHeader(tree: FileTreeApi, enabled: boolean) {
  const host = document.getElementById("file-tree-header");
  if (!host) return;
  host.innerHTML = "";
  const title = document.createElement("span");
  title.className = "tree-header-title";
  title.textContent = "FILES";
  const actions = document.createElement("span");
  actions.className = "tree-header-actions";

  const mkBtn = (label: string, title: string, fn: () => void) => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.title = title;
    b.disabled = !enabled;
    b.addEventListener("click", fn);
    return b;
  };

  actions.append(
    mkBtn("+", "New file", () => tree.newFile(tree.getSelectedFolder())),
    mkBtn("📁", "New folder", () => tree.newFolder(tree.getSelectedFolder())),
    mkBtn("↻", "Refresh", () => tree.refresh()),
  );
  host.append(title, actions);
}

export function setFileTreeWorkspace(path: string) {
  workspacePath = path;
  expanded.clear();
  expanded.add("");
  selected = null;
}
