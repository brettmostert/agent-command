import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

// npm run dev serves the page on its own port and passes /ws and /term to a
// daemon's web UI (ACMD_WEB, http://localhost:7434 by default).
const daemon = process.env.ACMD_WEB ?? "http://localhost:7434";
const pass = { target: daemon, ws: true, changeOrigin: true, headers: { origin: daemon } };

export default defineConfig({
  plugins: [svelte()],
  build: {
    outDir: "../internal/web/dist",
    emptyOutDir: true,
    // The licences of the packages in the page, which ship in acmd with it.
    license: { fileName: "licenses.txt" },
    target: "es2023",
    // The page's Content-Security-Policy allows no inline scripts.
    modulePreload: { polyfill: false },
    chunkSizeWarningLimit: 1500,
  },
  server: { port: 7435, proxy: { "/ws": pass, "/term": pass, "/release-notes.json": pass } },
  resolve: process.env.VITEST ? { conditions: ["browser"] } : undefined,
  test: {
    environment: "jsdom",
    include: ["test/**/*.test.ts"],
    setupFiles: ["test/setup.ts"],
    coverage: { provider: "v8", include: ["src/lib/**/*.ts"], exclude: ["src/lib/wire.gen.ts"], reporter: ["text-summary", "text"], thresholds: { lines: 80, functions: 80 } },
  },
});
