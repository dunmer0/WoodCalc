import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Portul fix 5173 este folosit de Tauri (devUrl).
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
});
