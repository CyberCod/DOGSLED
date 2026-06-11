import type { EditorApi } from "./editor/monaco";
import type { FileTreeApi } from "./editor/filetree";

export function registerShortcuts(editor: EditorApi, tree: FileTreeApi) {
  document.addEventListener("keydown", async (e) => {
    const treeFocused = document.activeElement?.closest("#file-tree");

    if (e.ctrlKey && e.key === "s" && !e.shiftKey) {
      e.preventDefault();
      if (await editor.saveActive()) editor.flashStatus("Saved");
      return;
    }
    if (e.ctrlKey && e.shiftKey && e.key === "S") {
      e.preventDefault();
      await editor.saveActiveAs();
      return;
    }
    if (e.ctrlKey && e.key === "n" && !e.shiftKey) {
      e.preventDefault();
      await tree.newFile(tree.getSelectedFolder());
      return;
    }
    if (e.ctrlKey && e.shiftKey && e.key === "N") {
      e.preventDefault();
      await tree.newFolder(tree.getSelectedFolder());
      return;
    }
    if (e.ctrlKey && e.key === "w" && !e.shiftKey) {
      e.preventDefault();
      const p = editor.getActivePath();
      if (p) editor.closeTab(p);
      return;
    }
    if (e.ctrlKey && e.shiftKey && e.key === "W") {
      e.preventDefault();
      editor.closeAllTabs();
      return;
    }
    if (treeFocused && e.key === "F2") {
      e.preventDefault();
      tree.renameSelected();
      return;
    }
    if (treeFocused && e.key === "Delete") {
      e.preventDefault();
      await tree.deleteSelected();
    }
  });
}
