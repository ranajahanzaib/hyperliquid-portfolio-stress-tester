import { expect, test } from "@playwright/test";

test("edit a scenario and compare it against a saved baseline", async ({ page, request }) => {
  const name = `Workspace check ${crypto.randomUUID()}`;
  const api = `http://127.0.0.1:${process.env.STRESSLAB_TEST_API_PORT ?? "8788"}`;
  try {
    await page.route("**/api/v1/dataset/discover", (route) => route.fulfill({
      status: 200,
      headers: { "access-control-allow-origin": "*" },
      json: { positions: [] },
    }));
    await page.goto("/stress-test");
    await expect(page.getByText("Preview up to date.")).toBeVisible();
    await page.getByLabel("Shock (%)", { exact: true }).fill("-20");
    await expect(page.getByText("-$8,200.00").first()).toBeVisible();
    await page.getByLabel("Scenario name").fill(name);
    await page.getByRole("button", { name: "Save as new" }).click();
    await expect(page.getByText("Scenario saved.")).toBeVisible();
    await page.getByRole("link", { name: "Compare saved scenarios" }).click();
    await expect(page.getByRole("heading", { name: "Scenario comparison" })).toBeVisible();
    await expect(page.getByLabel(name)).toBeVisible();
    await page.getByLabel(name).check();
    await page.getByRole("button", { name: "Compare scenarios" }).click();
    await expect(page.getByRole("heading", { name: "Scenario by market heatmap" })).toBeVisible();
    await expect(page.getByText("P&L difference from baseline")).toBeVisible();
  } finally {
    const response = await request.get(`${api}/api/v1/scenarios`);
    if (response.ok()) {
      const records = await response.json() as { scenario: { id: string; name: string }; builtin: boolean }[];
      const created = records.find((r) => !r.builtin && r.scenario.name === name);
      if (created) await request.delete(`${api}/api/v1/scenarios/${encodeURIComponent(created.scenario.id)}`);
    }
  }
});
