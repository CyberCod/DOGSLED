import { invoke } from "@tauri-apps/api/core";
import type { EditorApi } from "./monaco";
import type { FileTreeApi } from "./filetree";

export interface ToolbarApi {
  setEnabled: (on: boolean) => void;
}

export function initToolbar(
  editor: EditorApi,
  tree: FileTreeApi,
): ToolbarApi {
  const saveBtn = document.getElementById("btn-save") as HTMLButtonElement;
  const saveAsBtn = document.getElementById("btn-save-as") as HTMLButtonElement;
  const newFileBtn = document.getElementById("btn-new-file") as HTMLButtonElement;
  const newFolderBtn = document.getElementById("btn-new-folder") as HTMLButtonElement;
  const handoffL = document.getElementById("handoff-left") as HTMLButtonElement;
  const handoffR = document.getElementById("handoff-right") as HTMLButtonElement;

  const buttons = [saveBtn, saveAsBtn, newFileBtn, newFolderBtn, handoffL, handoffR];

  saveBtn?.addEventListener("click", async () => {
    const ok = await editor.saveActive();
    if (ok) editor.flashStatus("Saved");
  });

  saveAsBtn?.addEventListener("click", () => editor.saveActiveAs());

  newFileBtn?.addEventListener("click", () => tree.newFile(tree.getSelectedFolder()));

  newFolderBtn?.addEventListener("click", () => tree.newFolder(tree.getSelectedFolder()));

  return {
    setEnabled(on) {
      buttons.forEach((b) => {
        if (b) b.disabled = !on;
      });
    },
  };
}

export function wireHandoff(editor: EditorApi) {
  document.querySelector("#handoff-left")?.addEventListener("click", async () => {
    const content = editor.getSelectionOrActive();
    if (!content) return;
    await invoke("handoff_content", {
      from: "left",
      to: "right",
      content,
      mode: "verification",
    });
  });

  document.querySelector("#handoff-right")?.addEventListener("click", async () => {
    const content = editor.getSelectionOrActive();
    if (!content) return;
    await invoke("handoff_content", {
      from: "right",
      to: "left",
      content,
      mode: "planner",
    });
  });
}
