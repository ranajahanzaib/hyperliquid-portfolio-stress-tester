import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

const routes = [
  "/", "/accounts", "/accounts/0x1234567890123456789012345678901234567890",
  "/positions", "/markets", "/markets/BTC", "/snapshots", "/data",
  "/methodology", "/settings", "/stress-test", "/compare", "/leverage",
  "/reverse-stress", "/reports",
];
const viewports = [
  { name: "desktop", width: 1280, height: 900 },
  { name: "tablet", width: 820, height: 1024 },
  { name: "mobile", width: 390, height: 844 },
];

for (const viewport of viewports) {
  for (const route of routes) {
    test(`WCAG 2.2 AA and layout: ${viewport.name} ${route}`, async ({ page }, testInfo) => {
      await page.setViewportSize(viewport);
      await page.route("**/api/v1/dataset/discover", (r) => r.fulfill({
        headers: { "access-control-allow-origin": "*" },
        json: { positions: [], account_values: [], candles_1m: [] },
      }));
      await page.route("**/api/v1/explorer/snapshots", (r) => r.fulfill({
        headers: { "access-control-allow-origin": "*" }, json: [],
      }));
      await page.goto(route);
      await expect(page.locator("h1").first()).toBeVisible();
      await expect(page.locator("body")).toBeVisible();
      const results = await new AxeBuilder({ page })
        .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
        .analyze();
      if (results.violations.length) {
        await testInfo.attach("accessibility-violations", {
          body: JSON.stringify(results.violations, null, 2), contentType: "application/json",
        });
      }
      expect(results.violations.map((v) => ({
        id: v.id, nodes: v.nodes.map((n) => n.target),
      }))).toEqual([]);
      expect(await page.locator("body").evaluate((b) => b.scrollWidth)).toBeLessThanOrEqual(viewport.width);
    });
  }
}

test("interactive navigation and explorer dialogs meet WCAG 2.2 AA", async ({ page }) => {
  await page.route("**/api/v1/explorer/snapshots", (r) => r.fulfill({
    headers: { "access-control-allow-origin": "*" },
    json: [{ date: "2025-12-15", positions: true, account_values: false }],
  }));
  await page.route("**/api/v1/explorer/2025-12-15/**", (r) => r.fulfill({
    headers: { "access-control-allow-origin": "*" },
    json: { date: "2025-12-15", total: 1, limit: 50, offset: 0, venues: ["hyperliquid"],
      items: [{ account: "0x1234567890123456789012345678901234567890", market: "BTC",
        venue: "hyperliquid", position_count: 1, account_count: 1, market_count: 1,
        gross_exposure: 100, net_exposure: -100, long_exposure: 0, short_exposure: 100,
        quantity: -1, entry_price: 100, reference_price: 100, liquidation_price: 120,
        account_mode: "cross", leverage: 2 }] },
  }));
  async function check() {
    const result = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]).analyze();
    expect(result.violations.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target) }))).toEqual([]);
  }
  await page.goto("/accounts?snapshot=2025-12-15");
  await page.getByRole("button", { name: "Inspect" }).click();
  await expect(page.getByRole("dialog", { name: "Row details" })).toBeVisible();
  await check();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Open command palette" }).click();
  await check();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Switch to light theme" }).click();
  await check();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole("button", { name: "Open navigation" }).click();
  await check();
});
