// Capture the running dashboard with a hypothetical scenario based on sample positions.
const { chromium } = require('../apps/web/node_modules/@playwright/test');

async function main() {
  const browser = await chromium.launch({
    headless: true,
    ...(process.env.STRESSLAB_BROWSER_PATH ? { executablePath: process.env.STRESSLAB_BROWSER_PATH } : {}),
  });
  try {
    const date = process.env.STRESSLAB_SNAPSHOT_DATE || '2025-12-15';
    const api = process.env.STRESSLAB_API_URL || 'http://127.0.0.1:8787';
    const response = await fetch(`${api}/api/v1/snapshots/${date}/positions?limit=500`);
    if (!response.ok) throw new Error(`Position request returned ${response.status}`);
    const { items } = await response.json();
    const rules = [
      ['BTC', -1, -10], ['ETH', -1, -15], ['SOL', 1, -20],
      ['HYPE', -1, 12], ['XRP', -1, -8],
    ];
    const positions = rules.map(([market, side, shock]) => {
      const candidates = items.filter(row => row.market === market && Math.sign(row.size) === side
        && row.entry_price > 0 && row.estimated_reference_price > 0);
      candidates.sort((a, b) => Math.abs(b.source_notional) - Math.abs(a.source_notional));
      if (!candidates.length) throw new Error(`No suitable ${market} position in the first 500 rows`);
      return { ...candidates[0], shock };
    });
    const page = await browser.newPage({ viewport: { width: 1440, height: 1000 }, deviceScaleFactor: 1 });
    await page.goto(process.env.STRESSLAB_WEB_URL || 'http://127.0.0.1:3000', { waitUntil: 'domcontentloaded' });
    await page.addStyleTag({ content: 'nextjs-portal { display: none !important; }' });
    await page.waitForFunction(() => document.querySelector('[aria-label="Historical snapshot"]')?.value, null, { timeout: 120_000 });
    await page.getByLabel('Historical snapshot').selectOption(date);
    await page.getByRole('button', { name: 'Load historical analytics' }).click();
    await page.getByText(/Loaded [\d,]+ historical positions/).first().waitFor({ timeout: 120_000 });
    await page.getByRole('button', { name: 'Configure scenario' }).click();
    for (const [index, position] of positions.entries()) {
      if (index > 0) await page.getByRole('button', { name: '+ Add position' }).click();
      const label = `Position ${index + 1}`;
      await page.getByLabel(`${label} market`, { exact: true }).fill(position.market);
      await page.getByLabel(`${label} signed quantity`).fill(String(position.size));
      await page.getByLabel(`${label} entry price`).fill(String(position.entry_price));
      await page.getByLabel(`${label} reference price`).fill(String(position.estimated_reference_price));
      await page.getByLabel(`${label} price shock percent`).fill(String(position.shock));
      if (index === 1) await page.screenshot({ path: 'docs/screenshots/scenario-builder.png' });
    }
    await page.getByRole('button', { name: 'Run simulation' }).click();
    await page.getByText(/Incremental P&L/).waitFor({ timeout: 120_000 });
    await page.getByRole('button', { name: 'Close scenario workspace' }).click();
    await page.getByRole('img', { name: 'Horizontal bars of scenario P and L by market' }).waitFor();
    await page.evaluate(() => window.scrollTo(0, 0));
    await page.screenshot({ path: 'docs/screenshots/overview.png' });
    await page.getByRole('button', { name: 'Switch to light theme' }).click();
    await page.screenshot({ path: 'docs/screenshots/light-theme.png' });
    await page.getByRole('button', { name: 'Switch to dark theme' }).click();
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
