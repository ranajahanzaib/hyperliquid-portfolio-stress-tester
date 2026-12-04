import { defineConfig, devices } from "@playwright/test";

const webPort = Number(process.env.STRESSLAB_TEST_WEB_PORT ?? "3004");
const apiPort = Number(process.env.STRESSLAB_TEST_API_PORT ?? "8788");
const webOrigin = `http://127.0.0.1:${webPort}`;
const webStart = process.env.CI
  ? `cd ../.. && pnpm --dir apps/web exec next start --hostname 127.0.0.1 --port ${webPort}`
  : `cd ../.. && NEXT_PUBLIC_STRESSLAB_API_URL=http://127.0.0.1:${apiPort} pnpm --dir apps/web build && pnpm --dir apps/web exec next start --hostname 127.0.0.1 --port ${webPort}`;

export default defineConfig({
  testDir: "./e2e",
  fullyParallel: true,
  reporter: "list",
  use: {
    baseURL: webOrigin,
    ...devices["Desktop Chrome"],
    headless: true,
  },
  webServer: [
    {
      command: `cd ../.. && STRESSLAB_API_BIND=127.0.0.1 STRESSLAB_API_PORT=${apiPort} STRESSLAB_WEB_ORIGINS=${webOrigin} cargo run --bin stresslab`,
      url: `http://127.0.0.1:${apiPort}/health`,
      reuseExistingServer: !process.env.CI,
      timeout: 300_000,
    },
    {
      command: webStart,
      url: webOrigin,
      reuseExistingServer: !process.env.CI,
      timeout: 300_000,
    },
  ],
});
