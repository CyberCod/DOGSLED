export interface ContextMenuItem {
  label: string;
  shortcut?: string;
  disabled?: boolean;
  action: () => void;
}

let menuEl: HTMLDivElement | null = null;

function ensureMenu(): HTMLDivElement {
  if (!menuEl) {
    menuEl = document.createElement("div");
    menuEl.className = "context-menu";
    menuEl.style.display = "none";
    document.body.append(menuEl);
    document.addEventListener("click", hideContextMenu);
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") hideContextMenu();
    });
  }
  return menuEl;
}

export function hideContextMenu() {
  if (menuEl) menuEl.style.display = "none";
}

export function showContextMenu(x: number, y: number, items: ContextMenuItem[]) {
  const menu = ensureMenu();
  menu.innerHTML = "";
  for (const item of items) {
    const row = document.createElement("button");
    row.type = "button";
    row.className = "context-menu-item";
    row.disabled = !!item.disabled;
    const label = document.createElement("span");
    label.textContent = item.label;
    row.append(label);
    if (item.shortcut) {
      const sc = document.createElement("span");
      sc.className = "context-menu-shortcut";
      sc.textContent = item.shortcut;
      row.append(sc);
    }
    row.addEventListener("click", (e) => {
      e.stopPropagation();
      hideContextMenu();
      if (!item.disabled) item.action();
    });
    menu.append(row);
  }
  menu.style.display = "block";
  const rect = menu.getBoundingClientRect();
  const left = Math.min(x, window.innerWidth - rect.width - 4);
  const top = Math.min(y, window.innerHeight - rect.height - 4);
  menu.style.left = `${Math.max(4, left)}px`;
  menu.style.top = `${Math.max(4, top)}px`;
}
