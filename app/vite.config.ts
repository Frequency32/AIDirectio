import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [svelte()],
  resolve: process.env.VITEST ? { conditions: ["browser"] } : {},
  test: { environment: "happy-dom" },
  // Only this computer may open the development page.
  server: { host: "127.0.0.1", port: 5173, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  // Files stay files: the app's security policy allows no inlined scripts or fonts.
  build: { assetsInlineLimit: 0 },
});
