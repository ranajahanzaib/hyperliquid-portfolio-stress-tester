import { expect, test } from "@playwright/test";

test("dashboard displays discovered snapshots and toggles themes", async ({
  page,
}) => {
  // Keep browser tests independent of the upstream dataset service and local caches.
  await page.route("**/api/v1/dataset/discover", async (route) => {
    await route.fulfill({
      status: 200,
      headers: { "access-control-allow-origin": "*" },
      json: {
        repository: "Hydromancer/hyperliquid-reservoir",
        revision: "test fixture",
        positions: [
          { path: "snapshots/positions_2025-12-15.parquet", bytes: 8202834 },
          { path: "snapshots/positions_2025-12-16.parquet", bytes: 8202834 },
        ],
        account_values: [],
        candles_1m: [],
        source_url: "https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir",
        note: "Discovery fixture for browser tests.",
      },
    });
  });
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "Risk overview" }),
  ).toBeVisible();
  await expect(page.getByText("2 position snapshots discovered")).toBeVisible();
  await expect(page.getByLabel("Historical snapshot")).toHaveValue(
    /\d{4}-\d{2}-\d{2}/,
  );
  await page.getByRole("button", { name: "Switch to light theme" }).click();
  await expect(page.locator("html")).toHaveClass(/light/);
});

test("scenario applies signed position shocks and keeps unverified equity unavailable", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Configure scenario" }).click();
  await page.getByLabel("Position 1 signed quantity").fill("0.5");
  await page.getByLabel("Position 1 entry price").fill("100");
  await page.getByLabel("Position 1 reference price").fill("100");
  await page.getByLabel("Position 1 price shock percent").fill("-10");
  await page.getByRole("button", { name: "Run simulation" }).click();
  await expect(page.getByRole("status").last()).toContainText(
    "Incremental P&L  −$5.00",
  );
  await expect(page.getByRole("status").last()).toContainText(
    "Equity  unavailable",
  );
});

test("mobile dashboard fits the viewport", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "Risk overview" }),
  ).toBeVisible();
  const overflows = await page
    .locator("body")
    .evaluate((body) => body.scrollWidth > window.innerWidth);
  expect(overflows).toBe(false);
});
