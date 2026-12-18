import { expect, test } from "@playwright/test";

test("save, preview and export a report", async ({ page, request }) => {
  await page.goto("/reports");
  await page.getByLabel("Portfolio ID").fill("Browser test portfolio");
  await page.getByLabel("Dataset revision").fill("test inputs");
  await page.getByLabel("Scenario name").fill("Down shock");
  await page.getByLabel("Data-quality warnings (one per line)").fill("Collateral unverified");
  await page.getByRole("button", { name: "Save report" }).click();
  await expect(page.getByRole("status")).toHaveText("Report saved.");
  await expect(page.frameLocator('iframe[title="Report preview"]').getByText("Collateral unverified")).toBeVisible();
  const pdf = await page.getByRole("link", { name: "PDF", exact: true }).getAttribute("href");
  const parquet = await page.getByRole("link", { name: "PARQUET", exact: true }).getAttribute("href");
  expect((await (await request.get(pdf!)).body()).subarray(0, 5).toString()).toBe("%PDF-");
  expect((await (await request.get(parquet!)).body()).subarray(0, 4).toString()).toBe("PAR1");
});
