import { invoke } from "@tauri-apps/api/core";
import { personaFor } from "../panels/personas";

type Panel = "left" | "right";

interface SessionView {
  id: string;
  display_name: string;
}

interface ModelPreset {
  id: string;
  label: string;
  model: string;
}

const panelState = new Map<
  Panel,
  { sessionSelect: HTMLSelectElement; modelSelect: HTMLSelectElement }
>();

export async function initSessions(panel: Panel, headerId: string) {
  const header = document.getElementById(headerId)!;
  header.innerHTML = "";

  const persona = personaFor(panel);
  const label = document.createElement("span");
  label.className = "panel-title";
  label.textContent = `${persona.emoji} ${persona.name}`.trim();
  label.title = `Agent: ${persona.agent}`;

  const sessionSelect = document.createElement("select");
  sessionSelect.id = `sessions-${panel}`;
  sessionSelect.disabled = true;

  const modelSelect = document.createElement("select");
  modelSelect.id = `models-${panel}`;
  const noneModel = document.createElement("option");
  noneModel.value = "";
  noneModel.textContent = "Panel default";
  modelSelect.append(noneModel);

  const newBtn = document.createElement("button");
  newBtn.textContent = "New";
  newBtn.title = "Create a new session on this panel";
  newBtn.disabled = true;
  newBtn.addEventListener("click", async () => {
    const title = prompt("Session title", persona.name) ?? persona.name;
    const session = await invoke<{ id: string }>("create_session", { title });
    await refreshSessions(sessionSelect, session.id, panel);
  });

  header.append(label, sessionSelect, modelSelect, newBtn);
  panelState.set(panel, { sessionSelect, modelSelect });

  const models = await invoke<ModelPreset[]>("get_model_presets");
  for (const m of models) {
    const opt = document.createElement("option");
    opt.value = m.model;
    opt.textContent = m.label;
    modelSelect.append(opt);
  }
  if (persona.default_model) {
    modelSelect.value = persona.default_model;
  }

  sessionSelect.addEventListener("change", () => openSelected(panel));
  modelSelect.addEventListener("change", () => {
    if (sessionSelect.value) openSelected(panel);
  });

  await refreshSessions(sessionSelect, undefined, panel);
}

export async function openSessionExplicit(panel: Panel, sessionId: string) {
  const ui = panelState.get(panel);
  if (!ui) return;
  ui.sessionSelect.disabled = false;
  await refreshSessions(ui.sessionSelect, sessionId, panel);
  const newBtn = document.querySelector<HTMLButtonElement>(
    `#header-${panel} button`,
  );
  if (newBtn) newBtn.disabled = false;
}

async function openSelected(panel: Panel) {
  const ui = panelState.get(panel);
  if (!ui) return;
  const id = ui.sessionSelect.value;
  if (!id) return;
  const model = ui.modelSelect.value || null;
  try {
    await invoke("open_session", { id, panel, model });
  } catch (e) {
    console.error(e);
    alert(`Failed to start agent (${panel}): ${e}`);
  }
}

async function refreshSessions(
  select: HTMLSelectElement,
  selectId: string | undefined,
  panel: Panel,
) {
  const sessions = await invoke<SessionView[]>("list_sessions");
  select.innerHTML = "";
  const empty = document.createElement("option");
  empty.value = "";
  empty.textContent = sessions.length === 0 ? "— pick workspace first —" : "— session —";
  select.append(empty);
  for (const s of sessions) {
    const opt = document.createElement("option");
    opt.value = s.id;
    opt.textContent = s.display_name;
    opt.title = s.display_name;
    select.append(opt);
  }
  if (selectId) {
    select.value = selectId;
    await openSelected(panel);
  }
}
