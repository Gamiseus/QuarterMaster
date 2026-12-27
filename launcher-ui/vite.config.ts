/// <reference types="vitest/config" />
import { defaultClientConditions, defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

export default defineConfig(({ mode }) => ({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    // QM Engine's completion reads the editor schemas in ../schemas, and the mock backend
    // reads the mod templates in ../templates and the language packs in ../languages.
    fs: { allow: [".", "../schemas", "../templates", "../languages"] },
  },
  // Svelte 5 components must resolve to the browser build under Vitest; extend (never replace)
  // Vite's client defaults, or the production bundle would pick Svelte's server entry.
  resolve: mode === "test" ? { conditions: [...defaultClientConditions, "browser"] } : undefined,
  // Packages only a later page uses are found at the start too: found on the way, they reload the page.
  optimizeDeps: { entries: ["index.html", "src/**/*.{svelte,ts}"] },
  build: {
    target: "es2022",
  },
  test: {
    environment: "jsdom",
    include: ["tests/unit/**/*.test.ts"],
  },
}));
