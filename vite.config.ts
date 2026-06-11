import { defineConfig } from "vite";
import monacoEditorPlugin from "vite-plugin-monaco-editor";

export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  plugins: [
    (monacoEditorPlugin as { default: typeof monacoEditorPlugin }).default({
      languageWorkers: ["editorWorkerService", "typescript", "json", "html", "css"],
    }),
  ],
});
