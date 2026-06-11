import { invoke } from "@tauri-apps/api/core";

export interface PanelPersona {
  name: string;
  agent: string;
  default_model: string | null;
  emoji: string;
  accent: string;
}

export interface PanelPersonas {
  left: PanelPersona;
  right: PanelPersona;
}

let personas: PanelPersonas | null = null;

export async function loadPanelPersonas(): Promise<PanelPersonas> {
  personas = await invoke<PanelPersonas>("get_panel_personas");
  applyPanelChrome(personas);
  return personas;
}

export function getPersonas(): PanelPersonas | null {
  return personas;
}

export function personaFor(panel: "left" | "right"): PanelPersona {
  if (!personas) {
    return {
      name: panel === "left" ? "Bear" : "Scout",
      agent: "code-puppy",
      default_model: null,
      emoji: "",
      accent: "#569cd6",
    };
  }
  return panel === "left" ? personas.left : personas.right;
}

function applyPanelChrome(p: PanelPersonas) {
  const leftPanel = document.getElementById("panel-left");
  const rightPanel = document.getElementById("panel-right");
  if (leftPanel) {
    leftPanel.style.setProperty("--panel-accent", p.left.accent);
  }
  if (rightPanel) {
    rightPanel.style.setProperty("--panel-accent", p.right.accent);
  }
  const leftInput = document.getElementById("input-left") as HTMLInputElement | null;
  const rightInput = document.getElementById("input-right") as HTMLInputElement | null;
  if (leftInput) {
    leftInput.placeholder = `Message ${p.left.emoji} ${p.left.name}…`.trim();
  }
  if (rightInput) {
    rightInput.placeholder = `Message ${p.right.emoji} ${p.right.name}…`.trim();
  }
}
