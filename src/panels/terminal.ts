import { Terminal } from "xterm";
import { FitAddon } from "@xterm/addon-fit";
import "xterm/css/xterm.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Panel = "left" | "right";

const terminals = new Map<Panel, Terminal>();
const fits = new Map<Panel, FitAddon>();

export function initPanel(
  panel: Panel,
  hostId: string,
  inputId: string,
  sendId: string,
) {
  const host = document.getElementById(hostId)!;
  const term = new Terminal({
    theme: {
      background: "#1e1e1e",
      foreground: "#d4d4d4",
    },
    fontSize: 13,
    fontFamily: "Consolas, 'Cascadia Mono', monospace",
    convertEol: true,
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.open(host);
  terminals.set(panel, term);
  fits.set(panel, fit);

  const fitTerminal = () => {
    try {
      fit.fit();
      const dims = fit.proposeDimensions();
      if (dims && dims.cols > 0 && dims.rows > 0) {
        invoke("pty_resize", {
          panel,
          cols: dims.cols,
          rows: dims.rows,
        }).catch(() => {});
      }
    } catch {
      /* host may be hidden during layout */
    }
  };

  requestAnimationFrame(fitTerminal);
  window.addEventListener("dogsled-layout-resize", fitTerminal);
  window.addEventListener("resize", fitTerminal);

  listen<{ panel: string; data: string }>("pty-output", (ev) => {
    const p = String(ev.payload.panel).toLowerCase();
    if (p === panel) {
      const raw = atob(ev.payload.data);
      const bytes = new Uint8Array(raw.length);
      for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
      term.write(bytes);
    }
  });

  listen<{ panel: string; message: string; ok: boolean }>("pty-status", (ev) => {
    const p = String(ev.payload.panel).toLowerCase();
    if (p === panel) {
      const prefix = ev.payload.ok ? "\r\n\x1b[90m" : "\r\n\x1b[31m";
      term.write(`${prefix}[dogsled] ${ev.payload.message}\x1b[0m\r\n`);
    }
  });

  const input = document.getElementById(inputId) as HTMLInputElement;
  const send = () => {
    const line = input.value;
    if (!line.trim()) return;
    const data = line + "\r";
    term.write(`\r\n\x1b[36m> ${line}\x1b[0m\r\n`);
    invoke("pty_input", { panel, data }).catch((e) => {
      term.writeln(`\x1b[31m[dogsled] send failed: ${e}\x1b[0m`);
    });
    input.value = "";
  };
  document.getElementById(sendId)!.addEventListener("click", send);
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") send();
  });

  const ro = new ResizeObserver(() => fitTerminal());
  ro.observe(host);
}

export function writeln(panel: Panel, text: string) {
  terminals.get(panel)?.writeln(text);
}
