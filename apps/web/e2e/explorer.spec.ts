import { expect, test } from "@playwright/test";

const wallet = "0x1234567890123456789012345678901234567890";
const row = {
  account: wallet, market: "BTC", venue: "hyperliquid", position_count: 2,
  account_count: 1, market_count: 1, gross_exposure: 1200, net_exposure: -200,
  long_exposure: 500, short_exposure: 700, quantity: -2, entry_price: 100,
  reference_price: 110, liquidation_price: null, account_mode: "unknown", leverage: null,
};

test.beforeEach(async ({ page }) => {
  await page.route("**/api/v1/explorer/snapshots", (route) => route.fulfill({
    headers: { "access-control-allow-origin": "*" },
    json: [{ date: "2025-12-15", positions: true, account_values: false }],
  }));
  await page.route("**/api/v1/explorer/2025-12-15/*?*", (route) => {
    const url = new URL(route.request().url());
    const resource = url.pathname.split("/").at(-1);
    return route.fulfill({
      headers: { "access-control-allow-origin": "*" },
      json: {
        date: "2025-12-15", total: resource === "positions" ? 201 : 51,
        limit: Number(url.searchParams.get("limit")), offset: Number(url.searchParams.get("offset")),
        venues: ["hyperliquid"], items: [row],
      },
    });
  });
});

test("explorer navigation, filters, sorting, presets and row details", async ({ page }) => {
  await page.goto("/accounts?snapshot=2025-12-15");
  await expect(page.getByRole("heading", { name: "Accounts", exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "0x1234…7890" })).toBeVisible();
  await page.getByLabel("Search accounts").fill("1234");
  await page.getByRole("button", { name: "Search", exact: true }).click();
  await expect(page).toHaveURL(/search=1234/);
  await page.getByRole("button", { name: /Gross/ }).click();
  await expect(page).toHaveURL(/direction=asc/);
  await page.getByText("Saved filter presets").click();
  await page.getByLabel("Preset name").fill("My search");
  await page.getByRole("button", { name: "Save preset" }).click();
  await expect(page.getByRole("status")).toContainText("saved");
  await page.getByRole("button", { name: "Inspect" }).click();
  await expect(page.getByRole("dialog", { name: "Row details" })).toBeVisible();
  await page.getByRole("link", { name: "Account page" }).click();
  await expect(page.getByRole("heading", { name: "0x1234…7890" })).toBeVisible();
  await page.getByRole("button", { name: "Next" }).click();
  await expect(page).toHaveURL(/page=1/);
  await page.keyboard.press("Control+k");
  await expect(page.getByRole("dialog", { name: "Command palette" })).toBeVisible();
  await page.getByPlaceholder("Search pages").fill("Markets");
  await page.getByRole("link", { name: "Markets", exact: true }).last().click();
  await expect(page.getByRole("heading", { name: "Markets", exact: true })).toBeVisible();
});

test("mobile navigation and explorer pages fit the viewport", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/positions?snapshot=2025-12-15");
  await expect(page.getByRole("button", { name: "Inspect" })).toBeVisible();
  await page.getByRole("button", { name: "Open navigation" }).click();
  await page.getByRole("link", { name: "Snapshots" }).click();
  await expect(page.getByRole("heading", { name: "Snapshots" })).toBeVisible();
  expect(await page.locator("body").evaluate((body) => body.scrollWidth > window.innerWidth)).toBe(false);
});
