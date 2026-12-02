import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**", "**/engine-src/**", "**/engine/**", "**/data/**"] },
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: "chrome128",
    minify: "esbuild",
    sourcemap: false,
  },
});
