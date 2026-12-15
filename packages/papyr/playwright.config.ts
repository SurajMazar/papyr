import { defineConfig, devices } from "@playwright/test";

const port = 8738;

export default defineConfig({
  testDir: "test",
  timeout: 60_000,
  fullyParallel: true,
  reporter: process.env.CI ? "github" : "list",
  use: { baseURL: `http://127.0.0.1:${port}/` },
  webServer: {
    command: `node scripts/serve.mjs ${port}`,
    url: `http://127.0.0.1:${port}/packages/papyr/test/harness.html`,
    reuseExistingServer: !process.env.CI,
  },
  projects: [
    // PW_CHROMIUM_CHANNEL=chrome runs the Chromium tests in the installed Chrome.
    { name: "chromium", use: { ...devices["Desktop Chrome"], channel: process.env.PW_CHROMIUM_CHANNEL } },
    { name: "firefox", use: { ...devices["Desktop Firefox"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
});
