"use client";

import Link from "next/link";
import { useEffect, useMemo, useState, type ReactNode } from "react";

const api = process.env.NEXT_PUBLIC_STRESSLAB_API_URL ?? "http://127.0.0.1:8787";
const storageKey = "stresslab-workspace-portfolio";
type Position = {
  market: string; size: number; entry_price: number; reference_price: number; liquidation_price?: number | null;
};
type Rule = { kind: "global" | "market" | "venue" | "category"; target: string; percent: string };
type Scenario = { id: string; name: string; description?: string | null; shocks: unknown[] };
type RecordItem = { scenario: Scenario; builtin: boolean };
type PositionResult = {
  market: string; quantity: number; baseline_price: number; stressed_price: number; shock: number;
  baseline_notional: number; stressed_notional: number; pnl_change: number;
  liquidation_distance_pct: number | null; stressed_liquidation_distance_pct: number | null;
  threshold_crossed_baseline: boolean | null; threshold_crossed_stressed: boolean | null;
};
type Preview = {
  result: { baseline_gross: number; stressed_gross: number; net_exposure: number; pnl_change: number;
    baseline_equity: number | null; stressed_equity: number | null; positions: PositionResult[];
    market_pnl: Record<string, number>; equity_scope: string; assumptions: string[] };
  markets: { market: string; venue: string; category: string | null; resolved: { change: number; source: unknown | null } }[];
};
type Portfolio = { positions: Position[]; equity: string; verified: boolean; multiplier: string; targetLeverage?: string; marginRate?: string; source: string };
const sample: Portfolio = {
  positions: [
    { market: "BTC", size: 0.5, entry_price: 100000, reference_price: 100000 },
    { market: "ETH", size: -5, entry_price: 3000, reference_price: 3000 },
    { market: "SOL", size: 40, entry_price: 150, reference_price: 150 },
  ], equity: "", verified: false, multiplier: "1", source: "Hypothetical example",
};
const defaultRules: Rule[] = [{ kind: "global", target: "", percent: "-10" }];
const money = (n: number | null | undefined) => n == null ? "Unavailable" : new Intl.NumberFormat("en-US", {
  style: "currency", currency: "USD", maximumFractionDigits: 2,
}).format(n);
const pct = (n: number) => `${(n * 100).toFixed(1)}%`;
async function request<T>(path: string, options?: RequestInit): Promise<T> {
  const response = await fetch(`${api}${path}`, options);
  if (!response.ok) throw new Error(await response.text());
  return response.json() as Promise<T>;
}
function json(method: string, body: unknown, signal?: AbortSignal): RequestInit {
  return { method, headers: { "content-type": "application/json" }, body: JSON.stringify(body), signal };
}
function marketId(value: string) {
  const split = value.trim().split(":");
  return split.length > 1
    ? { kind: "hip3", dex: split[0].toLowerCase(), coin: split.slice(1).join(":").toUpperCase() }
    : { kind: "native", coin: split[0].toUpperCase() };
}
function scenarioFromRules(rules: Rule[], name: string, id = "workspace-draft"): Scenario {
  return { id, name, shocks: rules.map((r) => ({
    scope: r.kind === "global" ? { kind: "global" }
      : { kind: r.kind, value: r.kind === "market" ? marketId(r.target) : r.target.trim() },
    change: Number(r.percent) / 100,
  })) };
}
function rulesFromScenario(scenario: Scenario): Rule[] {
  return scenario.shocks.map((raw) => {
    const shock = raw as { scope: { kind: Rule["kind"]; value?: string | { kind: string; coin: string; dex?: string } }; change: number };
    const v = shock.scope.value;
    const target = typeof v === "string" ? v : v ? (v.dex ? `${v.dex}:${v.coin}` : v.coin) : "";
    return { kind: shock.scope.kind, target, percent: String(shock.change * 100) };
  });
}
function payload(portfolio: Portfolio, scenario: Scenario) {
  let multiplier = Number(portfolio.multiplier);
  if (portfolio.targetLeverage) {
    const leverage = Number(portfolio.targetLeverage);
    const equity = Number(portfolio.equity);
    const gross = portfolio.positions.reduce((total, p) => total + Math.abs(p.size * p.reference_price), 0);
    if (!portfolio.verified || equity <= 0 || leverage <= 0 || gross <= 0) {
      throw new Error("Target leverage requires verified positive equity and exposure.");
    }
    multiplier = leverage * equity / gross;
  }
  if (!Number.isFinite(multiplier) || multiplier <= 0) throw new Error("Position size multiplier must be positive.");
  return { scenario, positions: portfolio.positions.map((p) => ({ ...p, size: p.size * multiplier })),
    account_equity: portfolio.equity === "" ? null : Number(portfolio.equity),
    collateral_scope_verified: portfolio.verified };
}
function Frame({ title, children }: { title: string; children: ReactNode }) {
  return <main className="workspace-page">
    <nav className="lab-nav" aria-label="Scenario navigation">
      <Link href="/">Risk overview</Link><Link href="/stress-test" aria-current={title === "Scenario workspace" ? "page" : undefined}>Scenario workspace</Link>
      <Link href="/compare" aria-current={title === "Scenario comparison" ? "page" : undefined}>Compare</Link>
    </nav>
    <h1>{title}</h1>{children}
  </main>;
}
function Field({ label, children }: { label: string; children: ReactNode }) {
  return <label className="lab-field"><span>{label}</span>{children}</label>;
}
function Panel({ title, children }: { title: string; children: ReactNode }) {
  return <section className="card workspace-panel"><h2>{title}</h2>{children}</section>;
}
function Allocation({ preview }: { preview: Preview }) {
  const long = preview.result.positions.reduce((n, p) => n + (p.quantity > 0 ? p.baseline_notional : 0), 0);
  const short = preview.result.positions.reduce((n, p) => n + (p.quantity < 0 ? p.baseline_notional : 0), 0);
  const total = long + short;
  return <div>
    <h3>Baseline exposure allocation</h3>
    {[["Long", long], ["Short", short]].map(([label, value]) => <div className="workspace-bar" key={String(label)}>
      <span>{label}</span><div><i style={{ width: `${total ? Number(value) / total * 100 : 0}%` }} /></div><span>{money(Number(value))}</span>
    </div>)}
  </div>;
}
function Waterfall({ preview }: { preview: Preview }) {
  const all = Object.entries(preview.result.market_pnl).sort((a, b) => Math.abs(b[1]) - Math.abs(a[1]));
  const entries = all.slice(0, 8);
  if (all.length > 8) entries.push(["Other", all.slice(8).reduce((n, [, v]) => n + v, 0)]);
  const steps = entries.reduce<{ name: string; value: number; start: number; end: number }[]>((acc, [name, value]) => {
    const start = acc.at(-1)?.end ?? 0;
    return [...acc, { name, value, start, end: start + value }];
  }, []);
  const max = Math.max(1, ...steps.flatMap((s) => [Math.abs(s.start), Math.abs(s.end)]));
  return <div><h3>Risk contribution waterfall</h3>
    <svg className="workspace-chart" viewBox={`0 0 560 ${steps.length * 28 + 12}`} role="img" aria-label="Cumulative market profit and loss contributions">
      <line x1="280" x2="280" y1="0" y2={steps.length * 28} stroke="#788797" />
      {steps.map((s, i) => {
        const x = 280 + Math.min(s.start, s.end) / max * 140;
        return <g key={s.name}><text x="4" y={i * 28 + 17}>{s.name}</text>
          <rect x={x} y={i * 28 + 5} width={Math.max(1, Math.abs(s.value) / max * 140)} height="15" rx="2" fill={s.value < 0 ? "#df7180" : "#36bb8e"} />
          <text x="430" y={i * 28 + 17}>{money(s.value)}</text></g>;
      })}
    </svg>
  </div>;
}
function MarketHeatmap({ preview }: { preview: Preview }) {
  const max = Math.max(1, ...Object.values(preview.result.market_pnl).map(Math.abs));
  return <div><h3>Market stress heatmap</h3><div className="workspace-heat">
    {preview.markets.map((m) => {
      const pnl = preview.result.market_pnl[m.market] ?? 0;
      return <div key={m.market} style={{ background: pnl < 0 ? `rgba(209,70,90,${0.15 + 0.55 * Math.abs(pnl) / max})`
        : `rgba(35,165,119,${0.15 + 0.55 * Math.abs(pnl) / max})` }}>
        <strong>{m.market}</strong><span>{pct(m.resolved.change)}</span><span>{money(pnl)}</span>
      </div>;
    })}
  </div></div>;
}

export function ScenarioWorkspace() {
  const [portfolio, setPortfolio] = useState<Portfolio>(sample);
  const [rules, setRules] = useState<Rule[]>(defaultRules);
  const [name, setName] = useState("Workspace draft");
  const [records, setRecords] = useState<RecordItem[]>([]);
  const [preset, setPreset] = useState("");
  const [dates, setDates] = useState<string[]>([]);
  const [date, setDate] = useState("");
  const [query, setQuery] = useState("");
  const [accounts, setAccounts] = useState<string[]>([]);
  const [account, setAccount] = useState("");
  const [preview, setPreview] = useState<Preview | null>(null);
  const [previewKey, setPreviewKey] = useState("");
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [selected, setSelected] = useState(0);
  const [ready, setReady] = useState(false);
  useEffect(() => {
    queueMicrotask(() => {
      const saved = sessionStorage.getItem(storageKey);
      if (saved) {
        try { setPortfolio(JSON.parse(saved) as Portfolio); } catch { /* Ignore an invalid local draft. */ }
      }
      setReady(true);
    });
    void request<RecordItem[]>("/api/v1/scenarios").then(setRecords).catch(() => {});
    void request<{ positions: { path: string }[] }>("/api/v1/dataset/discover").then((d) => {
      setDates([...new Set(d.positions.map((p) => p.path.match(/\d{4}-\d{2}-\d{2}/)?.[0]).filter((v): v is string => Boolean(v)))].sort().reverse());
    }).catch(() => {});
  }, []);
  const scenario = useMemo(() => scenarioFromRules(rules, name.trim() || "Workspace draft"), [rules, name]);
  const currentKey = JSON.stringify({ portfolio, scenario });
  const stale = previewKey !== currentKey;
  useEffect(() => {
    if (!ready) return;
    sessionStorage.setItem(storageKey, JSON.stringify(portfolio));
    const controller = new AbortController();
    const timer = setTimeout(() => {
      void Promise.resolve().then(() => request<Preview>("/api/v1/workspace/preview", json("POST", payload(portfolio, scenario), controller.signal)))
        .then((p) => {
          if (!controller.signal.aborted) {
            setPreview(p); setPreviewKey(currentKey); setError("");
            setSelected((index) => Math.min(index, p.result.positions.length - 1));
          }
        })
        .catch((e: unknown) => { if (!controller.signal.aborted) setError(e instanceof Error ? e.message : "Preview failed."); });
    }, 400);
    return () => { clearTimeout(timer); controller.abort(); };
  }, [portfolio, scenario, ready, currentKey]);
  function changePortfolio(patch: Partial<Portfolio>) { setPortfolio((p) => ({ ...p, ...patch })); }
  function choosePreset(id: string) {
    setPreset(id);
    const record = records.find((r) => r.scenario.id === id);
    if (record) { setRules(rulesFromScenario(record.scenario)); setName(record.scenario.name); }
    else { setRules(defaultRules); setName("Workspace draft"); }
  }
  async function searchAccounts() {
    setBusy(true); setNotice(""); setError("");
    try {
      const r = await request<{ items: { account: string }[] }>(`/api/v1/snapshots/${date}/accounts?limit=50&account=${encodeURIComponent(query)}`);
      setAccounts(r.items.map((a) => a.account)); setAccount(r.items[0]?.account ?? "");
      if (!r.items.length) setNotice("No matching accounts.");
    } catch (e) { setError(e instanceof Error ? e.message : "Account search failed."); }
    finally { setBusy(false); }
  }
  async function loadAccount() {
    if (!account || !date) return;
    setBusy(true); setError(""); setNotice("");
    try {
      const base = `/api/v1/snapshots/${date}`;
      const items: Position[] = [];
      let offset = 0;
      let total = 1;
      while (offset < total) {
        const page = await request<{ total: number; items: (Position & { estimated_reference_price: number | null })[] }>(
          `${base}/positions?limit=500&offset=${offset}&account=${encodeURIComponent(account)}`);
        total = page.total;
        if (total > 5000) throw new Error("This account exceeds the 5,000 position simulation limit.");
        if (!page.items.length) break;
        for (const p of page.items) {
          if (!p.estimated_reference_price || p.estimated_reference_price <= 0) throw new Error(`Reference price unavailable for ${p.market}.`);
          items.push({ market: p.market, size: p.size, entry_price: p.entry_price,
            reference_price: p.estimated_reference_price, liquidation_price: p.liquidation_price });
        }
        offset += page.items.length;
      }
      if (!items.length || items.length !== total) throw new Error("Could not load the complete account.");
      let equity = ""; let verified = false;
      try {
        const a = await request<{ equity: number | null; equity_verified: boolean }>(`${base}/analytics?account=${encodeURIComponent(account)}`);
        if (a.equity_verified && a.equity !== null && a.equity > 0) { equity = String(a.equity); verified = true; }
      } catch { /* Equity remains unavailable when scope cannot be resolved. */ }
      setPortfolio({ positions: items, equity, verified, multiplier: "1", source: `${date} · ${account}` });
      setSelected(0); setNotice("Snapshot positions loaded. Reference prices are inferred from source notional.");
    } catch (e) { setError(e instanceof Error ? e.message : "Could not load account."); }
    finally { setBusy(false); }
  }
  async function saveScenario(update: boolean) {
    setBusy(true); setError(""); setNotice("");
    try {
      const id = update ? preset : crypto.randomUUID();
      const body = scenarioFromRules(rules, name.trim(), id);
      const saved = await request<RecordItem>(update ? `/api/v1/scenarios/${encodeURIComponent(id)}` : "/api/v1/scenarios",
        json(update ? "PATCH" : "POST", body));
      setRecords((old) => [...old.filter((r) => r.scenario.id !== id), saved]); setPreset(id);
      setNotice("Scenario saved.");
    } catch (e) { setError(e instanceof Error ? e.message : "Could not save scenario."); }
    finally { setBusy(false); }
  }
  const result = preview?.result;
  const chosen = result?.positions[selected];
  const sorted = result ? [...result.positions].sort((a, b) => b.pnl_change - a.pnl_change) : [];
  const selectedRecord = records.find((r) => r.scenario.id === preset);
  return <Frame title="Scenario workspace">
    <p>Build a stress scenario, preview its effects, and compare saved scenarios.</p>
    <div className="workspace-grid">
      <Panel title="Scenario inputs">
        <Field label="Snapshot date"><input type="date" value={date} list="workspace-dates" onChange={(e) => { setDate(e.target.value); setAccounts([]); setAccount(""); }} /></Field>
        <datalist id="workspace-dates">{dates.map((d) => <option key={d} value={d} />)}</datalist>
        <Field label="Account search"><input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Wallet address or prefix" /></Field>
        <button className="secondary" disabled={!date || busy} onClick={() => void searchAccounts()}>Search accounts</button>
        <Field label="Account"><select value={account} onChange={(e) => setAccount(e.target.value)}>
          <option value="">Select account</option>{accounts.map((a) => <option key={a} value={a}>{a}</option>)}
        </select></Field>
        <button className="secondary" disabled={!account || busy} onClick={() => void loadAccount()}>Load account</button>
        <p className="workspace-note">Portfolio · {portfolio.source} · {portfolio.positions.length} positions</p>
        <button className="secondary" onClick={() => { setPortfolio(sample); setSelected(0); }}>Use example portfolio</button>
        <Field label="Preset"><select value={preset} onChange={(e) => choosePreset(e.target.value)}>
          <option value="">New scenario</option>{records.map((r) => <option key={r.scenario.id} value={r.scenario.id}>{r.scenario.name}</option>)}
        </select></Field>
        <Field label="Scenario name"><input value={name} maxLength={120} onChange={(e) => setName(e.target.value)} /></Field>
        <h3>Shock rules</h3>
        <p className="workspace-note">Market rules take precedence over venue, category, and global rules.</p>
        {rules.map((r, i) => <div className="workspace-rule" key={i}>
          <Field label={`Scope ${i + 1}`}><select value={r.kind} onChange={(e) => setRules(rules.map((v, j) => i === j ? { ...v, kind: e.target.value as Rule["kind"] } : v))}>
            {["global", "market", "venue", "category"].map((k) => <option key={k}>{k}</option>)}
          </select></Field>
          {r.kind !== "global" && <Field label="Scope value"><input value={r.target} onChange={(e) => setRules(rules.map((v, j) => i === j ? { ...v, target: e.target.value } : v))} /></Field>}
          <Field label="Shock (%)"><input type="number" min="-99.9" max="1000" step="any" value={r.percent}
            onChange={(e) => setRules(rules.map((v, j) => i === j ? { ...v, percent: e.target.value } : v))} /></Field>
          <input aria-label={`Shock slider ${i + 1}`} type="range" min="-99" max="100" step="1" value={Math.min(100, Math.max(-99, Number(r.percent)))}
            onChange={(e) => setRules(rules.map((v, j) => i === j ? { ...v, percent: e.target.value } : v))} />
          <button className="secondary" onClick={() => setRules(rules.filter((_, j) => i !== j))}>Remove rule</button>
        </div>)}
        <button className="secondary" onClick={() => setRules([...rules, { kind: "market", target: "BTC", percent: "-20" }])}>Add rule</button>
        <h3>Collateral and size</h3>
        <Field label="Equity (USD, optional)"><input type="number" min="0" step="any" value={portfolio.equity} onChange={(e) => changePortfolio({ equity: e.target.value, verified: false })} /></Field>
        <label className="workspace-check"><input type="checkbox" checked={portfolio.verified} onChange={(e) => changePortfolio({ verified: e.target.checked })} /> Collateral scope verified</label>
        <Field label="Hypothetical position size multiplier"><input type="number" min="0.01" step="any" value={portfolio.multiplier}
          disabled={Boolean(portfolio.targetLeverage)} onChange={(e) => changePortfolio({ multiplier: e.target.value })} /></Field>
        <Field label="Target gross leverage (optional)"><input type="number" min="0.01" step="any" value={portfolio.targetLeverage ?? ""}
          onChange={(e) => changePortfolio({ targetLeverage: e.target.value })} /></Field>
        <Field label="Hypothetical margin rate (% of gross)"><input type="number" min="0" max="100" step="any" value={portfolio.marginRate ?? ""}
          onChange={(e) => changePortfolio({ marginRate: e.target.value })} /></Field>
        <p className="workspace-note">Target leverage scales positions to the specified multiple of verified equity. Thresholds stay at their supplied prices.</p>
        <div className="workspace-actions">
          <button className="secondary" disabled={busy} onClick={() => void saveScenario(false)}>Save as new</button>
          {selectedRecord && !selectedRecord.builtin && <button className="secondary" disabled={busy} onClick={() => void saveScenario(true)}>Update saved</button>}
          <button className="secondary" onClick={() => choosePreset(preset)}>Reset</button>
          <button className="secondary" onClick={() => { setRules([...rules]); setNotice("Preview requested."); }}>Run</button>
        </div>
      </Panel>
      <Panel title="Scenario impact">
        <p role="status" className="workspace-note">{stale ? "Preview pending. Results may be stale." : "Preview up to date."}</p>
        {result && preview ? <>
          <div className="workspace-kpis">
            <div><span>Equity before</span><strong>{money(result.baseline_equity)}</strong></div>
            <div><span>Equity after</span><strong>{money(result.stressed_equity)}</strong></div>
            <div><span>Incremental P&L</span><strong>{money(result.pnl_change)}</strong></div>
            <div><span>Gross exposure after</span><strong>{money(result.stressed_gross)}</strong></div>
          </div>
          <Waterfall preview={preview} /><Allocation preview={preview} /><MarketHeatmap preview={preview} />
        </> : <p>Waiting for the first preview.</p>}
      </Panel>
      <Panel title="Risk details">
        <h3>Top gains</h3><ul>{sorted.filter((p) => p.pnl_change > 0).slice(0, 5).map((p, i) => <li key={i}>{p.market} · {money(p.pnl_change)}</li>)}</ul>
        <h3>Top losses</h3><ul>{[...sorted].reverse().filter((p) => p.pnl_change < 0).slice(0, 5).map((p, i) => <li key={i}>{p.market} · {money(p.pnl_change)}</li>)}</ul>
        <h3>Threshold crossings</h3>
        <p>{result ? result.positions.filter((p) => p.threshold_crossed_stressed === true && p.threshold_crossed_baseline === false).length : 0} newly crossed</p>
        {result && <ul>{result.positions.filter((p) => p.threshold_crossed_stressed === true && p.threshold_crossed_baseline === false)
          .map((p, i) => <li key={i}>{p.market} · {p.quantity > 0 ? "Long" : "Short"}</li>)}</ul>}
        <h3>Margin coverage</h3>
        <p>{result ? result.positions.filter((p) => p.liquidation_distance_pct !== null).length : 0} of {result?.positions.length ?? 0} positions have reported thresholds.</p>
        {result?.stressed_equity != null && result.stressed_gross > 0 && portfolio.marginRate !== undefined && portfolio.marginRate !== ""
          && Number(portfolio.marginRate) > 0 && Number(portfolio.marginRate) <= 100 ? <p>
            Hypothetical margin {money(result.stressed_gross * Number(portfolio.marginRate) / 100)} · Coverage {(
              result.stressed_equity / (result.stressed_gross * Number(portfolio.marginRate) / 100)
            ).toFixed(2)}×
          </p> : <p className="workspace-note">Margin coverage requires verified equity and a positive hypothetical rate.</p>}
        <p className="workspace-note">Exchange margin requirements are unavailable. {result?.equity_scope ?? ""}</p>
        <h3>Unresolved scopes</h3>
        <p>{preview?.markets.filter((m) => !m.resolved.source).map((m) => m.market).join(", ") || "None"}</p>
        {preview && preview.markets.some((m) => !m.category) && <p className="workspace-note">
          Unclassified markets · {preview.markets.filter((m) => !m.category).map((m) => m.market).join(", ")}
        </p>}
        {result?.baseline_equity == null && <p className="workspace-note">Collateral scope is unverified.</p>}
        <h3>Position inspector</h3>
        <Field label="Position"><select value={selected} onChange={(e) => setSelected(Number(e.target.value))}>
          {result?.positions.map((p, i) => <option key={i} value={i}>{i + 1} · {p.market}</option>)}
        </select></Field>
        {chosen && <dl className="workspace-inspector">
          <dt>Quantity</dt><dd>{chosen.quantity}</dd><dt>Price before / after</dt><dd>{money(chosen.baseline_price)} / {money(chosen.stressed_price)}</dd>
          <dt>Shock</dt><dd>{pct(chosen.shock)}</dd><dt>P&L</dt><dd>{money(chosen.pnl_change)}</dd>
          <dt>Threshold distance after</dt><dd>{chosen.stressed_liquidation_distance_pct === null ? "Unavailable" : `${chosen.stressed_liquidation_distance_pct.toFixed(1)}%`}</dd>
        </dl>}
      </Panel>
    </div>
    {error && <p role="alert">{error}</p>}{notice && <p role="status">{notice}</p>}
    <Link className="secondary" href="/compare" onClick={() => sessionStorage.setItem(storageKey, JSON.stringify(portfolio))}>Compare saved scenarios</Link>
  </Frame>;
}

export function ScenarioCompare() {
  const [portfolio, setPortfolio] = useState<Portfolio>(sample);
  const [records, setRecords] = useState<RecordItem[]>([]);
  const [selected, setSelected] = useState<string[]>([]);
  const [baseline, setBaseline] = useState("");
  const [previews, setPreviews] = useState<Record<string, Preview>>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [stale, setStale] = useState(false);
  useEffect(() => {
    queueMicrotask(() => {
      const saved = sessionStorage.getItem(storageKey);
      if (saved) {
        try { setPortfolio(JSON.parse(saved) as Portfolio); } catch { /* Use the example portfolio. */ }
      }
    });
    void request<RecordItem[]>("/api/v1/scenarios").then((items) => {
      setRecords(items);
      const first = items.slice(0, 3).map((r) => r.scenario.id);
      setSelected(first); setBaseline(first[0] ?? "");
    }).catch((e: unknown) => setError(e instanceof Error ? e.message : "Could not load scenarios."));
  }, []);
  function toggle(id: string) {
    const next = selected.includes(id) ? selected.filter((s) => s !== id) : [...selected, id];
    setSelected(next);
    if (!next.includes(baseline)) setBaseline(next[0] ?? "");
    setStale(true);
  }
  async function compare() {
    if (!selected.length) return;
    setBusy(true); setError("");
    try {
      const results = await Promise.all(selected.map(async (id) => {
        const record = records.find((r) => r.scenario.id === id);
        if (!record) throw new Error("Selected scenario is unavailable.");
        return [id, await request<Preview>("/api/v1/workspace/preview", json("POST", payload(portfolio, record.scenario)))] as const;
      }));
      setPreviews(Object.fromEntries(results)); setStale(false);
    } catch (e) { setError(e instanceof Error ? e.message : "Comparison failed."); }
    finally { setBusy(false); }
  }
  const visible = selected.filter((id) => previews[id]);
  const base = previews[baseline];
  const markets = [...new Set(visible.flatMap((id) => Object.keys(previews[id].result.market_pnl)))].sort();
  const maxPnl = Math.max(1, ...visible.map((id) => Math.abs(previews[id].result.pnl_change)));
  const maxMarket = Math.max(1, ...visible.flatMap((id) => Object.values(previews[id].result.market_pnl).map(Math.abs)));
  const title = (id: string) => records.find((r) => r.scenario.id === id)?.scenario.name ?? id;
  return <Frame title="Scenario comparison">
    <p>Compare saved scenarios against the same portfolio and inspect each market’s contribution.</p>
    <Panel title="Comparison inputs">
      <p>Portfolio · {portfolio.source} · {portfolio.positions.length} positions</p>
      <Link href="/stress-test">Change portfolio in scenario workspace</Link>
      <div className="workspace-choices">{records.map((r) => <label className="workspace-check" key={r.scenario.id}>
        <input type="checkbox" checked={selected.includes(r.scenario.id)} disabled={busy || (!selected.includes(r.scenario.id) && selected.length >= 6)}
          onChange={() => toggle(r.scenario.id)} /> {r.scenario.name}
      </label>)}</div>
      <Field label="Baseline scenario"><select value={baseline} onChange={(e) => setBaseline(e.target.value)} disabled={busy || !selected.length}>
        {selected.map((id) => <option key={id} value={id}>{title(id)}</option>)}
      </select></Field>
      <button className="secondary" disabled={busy || !selected.length} onClick={() => void compare()}>{busy ? "Comparing…" : "Compare scenarios"}</button>
    </Panel>
    {error && <p role="alert">{error}</p>}
    {stale && <p role="status">Selection changed. Run comparison to refresh results.</p>}
    {visible.length > 0 && base && <Panel title="Scenario results">
      <div className="table-wrap"><table className="table workspace-table">
        <thead><tr><th>Metric</th>{visible.map((id) => <th key={id}>{title(id)}{id === baseline ? " · baseline" : ""}</th>)}</tr></thead>
        <tbody>
          <tr><th scope="row">Equity after</th>{visible.map((id) => <td key={id}>{money(previews[id].result.stressed_equity)}</td>)}</tr>
          <tr><th scope="row">Incremental P&L</th>{visible.map((id) => <td key={id}>{money(previews[id].result.pnl_change)}</td>)}</tr>
          <tr><th scope="row">P&L difference from baseline</th>{visible.map((id) => <td key={id}>{money(previews[id].result.pnl_change - base.result.pnl_change)}</td>)}</tr>
          <tr><th scope="row">Gross exposure after</th>{visible.map((id) => <td key={id}>{money(previews[id].result.stressed_gross)}</td>)}</tr>
          <tr><th scope="row">New threshold crossings</th>{visible.map((id) => <td key={id}>{previews[id].result.positions.filter((p) => p.threshold_crossed_stressed === true && p.threshold_crossed_baseline === false).length}</td>)}</tr>
        </tbody>
      </table></div>
      <h3>Incremental P&L</h3>
      <div className="workspace-diverging">{visible.map((id) => {
        const value = previews[id].result.pnl_change;
        return <div key={id}><span>{title(id)}</span><div className="workspace-diverge-track">
          <i style={{ left: value < 0 ? `${50 - Math.abs(value) / maxPnl * 48}%` : "50%",
            width: `${Math.abs(value) / maxPnl * 48}%`, background: value < 0 ? "#df7180" : "#36bb8e" }} />
        </div><span>{money(value)}</span></div>;
      })}</div>
      <h3>Scenario by market heatmap</h3>
      <div className="table-wrap"><table className="table workspace-table">
        <thead><tr><th>Market</th>{visible.map((id) => <th key={id}>{title(id)}</th>)}</tr></thead>
        <tbody>{markets.map((market) => <tr key={market}><th scope="row">{market}</th>{visible.map((id) => {
          const value = previews[id].result.market_pnl[market] ?? 0;
          const alpha = 0.15 + 0.55 * Math.abs(value) / maxMarket;
          return <td key={id} style={{ background: value < 0 ? `rgba(209,70,90,${alpha})` : `rgba(35,165,119,${alpha})` }}>{money(value)}</td>;
        })}</tr>)}</tbody>
      </table></div>
    </Panel>}
  </Frame>;
}
