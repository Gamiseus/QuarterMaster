import { describe, expect, it } from "vitest";

// Every UI source file, as text (Vite glob import).
const sources = import.meta.glob(["../../src/**/*.{ts,svelte}", "!../../src/lib/bindings.ts"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

describe("no GitHub token", () => {
  it("no_token_ui_anywhere", () => {
    expect(Object.keys(sources).length).toBeGreaterThan(50);
    const hits = Object.entries(sources)
      .filter(([, text]) => /github[_ ]?token|GitHub token|token_rejected|api\.github\.com/i.test(text))
      .map(([path]) => path);
    expect(hits).toEqual([]);
  });
});
