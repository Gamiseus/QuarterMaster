import { defineConfig, devices } from "@playwright/test";

// The launcher's pages against sample data (src/lib/mock), in the Edge that Windows has.
export default defineConfig({
  testDir: "tests/e2e",
  reporter: "line",
  // The other tests run beside this one, so the machine is busy.
  timeout: 90_000,
  expect: { timeout: 30_000 },
  use: { ...devices["Desktop Edge"], channel: "msedge", baseURL: "http://localhost:5173" },
  webServer: { command: "npm run dev:mock", url: "http://localhost:5173", reuseExistingServer: true },
});
