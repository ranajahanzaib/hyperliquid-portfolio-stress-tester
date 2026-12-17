// Capture the running dashboard after loading the local sample snapshot.
const { chromium } = require('../apps/web/node_modules/@playwright/test');

async function main() {
  const browser = await chromium.launch({
    headless: true,
    ...(process.env.STRESSLAB_BROWSER_PATH ? { executablePath: process.env.STRESSLAB_BROWSER_PATH } : {}),
  });
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 1000 }, deviceScaleFactor: 1 });
    await page.goto(process.env.STRESSLAB_WEB_URL || 'http://127.0.0.1:3000', { waitUntil: 'domcontentloaded' });
    await page.addStyleTag({ content: 'nextjs-portal { display: none !important; }' });
    await page.waitForFunction(() => document.querySelector('[aria-label="Historical snapshot"]')?.value, null, { timeout: 120_000 });
    await page.getByLabel('Historical snapshot').selectOption(process.env.STRESSLAB_SNAPSHOT_DATE || '2025-12-15');
    await page.getByRole('button', { name: 'Load historical analytics' }).click();
    await page.getByText(/Loaded [\d,]+ historical positions/).first().waitFor({ timeout: 120_000 });
    await page.evaluate(() => window.scrollTo(0, 0));
    await page.screenshot({ path: 'docs/screenshots/overview.png' });
    await page.getByRole('button', { name: 'Switch to light theme' }).click();
    await page.screenshot({ path: 'docs/screenshots/light-theme.png' });
    await page.getByRole('button', { name: 'Switch to dark theme' }).click();
    await page.getByRole('button', { name: 'Configure scenario' }).click();
    await page.getByLabel('Position 1 signed quantity').fill('0.5');
    await page.getByLabel('Position 1 entry price').fill('100');
    await page.getByLabel('Position 1 reference price').fill('100');
    await page.getByLabel('Position 1 price shock percent').fill('-10');
    await page.screenshot({ path: 'docs/screenshots/scenario-builder.png' });
    await page.getByRole('button', { name: 'Close scenario workspace' }).click();
    await page.getByRole('button', { name: 'Account explorer' }).click();
    await page.getByRole('button', { name: 'Search', exact: true }).click();
    await page.getByText(/Showing [0-9]+ of [\d,]+ matching accounts/).waitFor({ timeout: 120_000 });
    await page.getByText('Historical account explorer').scrollIntoViewIfNeeded();
    await page.screenshot({ path: 'docs/screenshots/historical-explorer.png' });
  } finally {
    await browser.close();
  }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
