import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
export default defineConfig({ plugins: [vue()], clearScreen: false,
  server: { host: "127.0.0.1", port: 1420, strictPort: true },
  // Keep the eight-language catalog and framework separate from application
  // code. No network fetches, CDN dependencies or higher warning threshold.
  build: { rollupOptions: { output: { manualChunks(id) {
    const path = id.replace(/\\/g, "/");
    if (path.endsWith("/src/i18n.ts") || path.endsWith("/src/locales.ts")) return "locales";
    if (path.includes("/node_modules/vue/") || path.includes("/node_modules/@vue/") ||
        path.includes("/node_modules/@tauri-apps/")) return "framework";
  } } } },

});
