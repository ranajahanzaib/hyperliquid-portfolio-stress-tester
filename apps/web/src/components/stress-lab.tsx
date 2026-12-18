"use client";

import Link from "next/link";
import { useState, type ReactNode } from "react";

const api = process.env.NEXT_PUBLIC_STRESSLAB_API_URL ?? "http://127.0.0.1:8787";
const money = (v: number) => new Intl.NumberFormat("en-US", {
  style: "currency", currency: "USD", maximumFractionDigits: 2,
}).format(v);
const percent = (v: number) => `${(v * 100).toFixed(2)}%`;

async function calculate<T>(endpoint: string, body: unknown): Promise<T> {
  const response = await fetch(`${api}/api/v1/analytics/${endpoint}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!response.ok) throw new Error(await response.text());
  return response.json() as Promise<T>;
}

function Shell({ title, children }: { title: string; children: ReactNode }) {
  return (
    <main className="lab-page">
      <nav className="lab-nav" aria-label="Analysis navigation">
        <Link href="/">Risk overview</Link>
        <Link href="/leverage" aria-current={title === "Leverage Sensitivity Lab" ? "page" : undefined}>Leverage lab</Link>
        <Link href="/reverse-stress" aria-current={title === "Reverse Stress Testing" ? "page" : undefined}>Reverse stress</Link>
      </nav>
      <h1>{title}</h1>
      {children}
    </main>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return <label className="lab-field"><span>{label}</span>{children}</label>;
}

function Numeric({ label, value, onChange, min, max, step = "any" }: {
  label: string; value: string; onChange: (v: string) => void; min?: number; max?: number; step?: string;
}) {
  return <Field label={label}><input type="number" required value={value} min={min} max={max}
    step={step} onChange={(e) => onChange(e.target.value)} /></Field>;
}

type GridRow = {
  level: number; baseline_equity: number; gross_exposure: number; gross_leverage: number; zero_equity_shock: number | null;
  cells: { shock: number; pnl: number; stressed_equity: number }[];
};
type Sensitivity = {
  collateral: GridRow[]; position_size: GridRow[]; isolated_leverage: GridRow[]; assumptions: string[];
};

function axis(text: string, divisor = 1): number[] {
  const parts = text.split(",").map((v) => v.trim());
  if (parts.some((v) => !v || !Number.isFinite(Number(v)))) throw new Error("Enter comma separated numbers for each axis.");
  return parts.map((v) => Number(v) / divisor);
}

function Matrix({ title, rows }: { title: string; rows: GridRow[] }) {
  const [selected, setSelected] = useState<[number, number] | null>(null);
  const active = selected ? rows[selected[0]] : null;
  const cell = active && selected ? active.cells[selected[1]] : null;
  return (
    <section className="card lab-panel">
      <h2>{title}</h2>
      <p>Cells show stressed equity as a percentage of baseline equity. A border marks cells nearest the zero equity shock for that row.</p>
      <div className="table-wrap">
        <table className="table lab-matrix">
          <thead><tr><th>Level</th><th>Gross leverage</th>{rows[0].cells.map((c) => <th key={c.shock}>{percent(c.shock)}</th>)}<th>Zero equity shock</th></tr></thead>
          <tbody>{rows.map((row, rowIndex) => {
            const nearest = row.zero_equity_shock === null ? -1 : row.cells.reduce((best, c, i) =>
              Math.abs(c.shock - row.zero_equity_shock!) < Math.abs(row.cells[best].shock - row.zero_equity_shock!) ? i : best, 0);
            const inRange = row.zero_equity_shock !== null && row.zero_equity_shock >= row.cells[0].shock
              && row.zero_equity_shock <= row.cells[row.cells.length - 1].shock;
            return <tr key={row.level}>
              <th scope="row">{row.level}×</th>
              <td>{row.gross_leverage.toFixed(2)}×</td>
              {row.cells.map((c, i) => {
                const ratio = c.stressed_equity / row.baseline_equity;
                return <td key={c.shock} className={`lab-cell ${ratio <= 0 ? "loss" : ratio < 1 ? "down" : "up"} ${inRange && i === nearest ? "contour" : ""}`}>
                  <button type="button" aria-pressed={selected?.[0] === rowIndex && selected?.[1] === i}
                    aria-label={`Level ${row.level}, shock ${percent(c.shock)}, equity ${money(c.stressed_equity)}`}
                    onClick={() => setSelected([rowIndex, i])}>{percent(ratio)}</button>
                </td>;
              })}
              <td>{row.zero_equity_shock === null ? "Unavailable" : `${percent(row.zero_equity_shock)}${inRange ? "" : " (outside grid)"}`}</td>
            </tr>;
          })}</tbody>
        </table>
      </div>
      {active && cell && <p role="status">Level {active.level}× · Shock {percent(cell.shock)} · P&L {money(cell.pnl)} · Equity {money(cell.stressed_equity)}</p>}
    </section>
  );
}

export function LeverageLab() {
  const [equity, setEquity] = useState("100000");
  const [gross, setGross] = useState("200000");
  const [net, setNet] = useState("150000");
  const [collateral, setCollateral] = useState("10000");
  const [side, setSide] = useState<"long" | "short">("long");
  const [collateralAxis, setCollateralAxis] = useState("0.5, 0.75, 1, 1.25, 1.5");
  const [sizeAxis, setSizeAxis] = useState("0.5, 0.75, 1, 1.25, 1.5");
  const [leverageAxis, setLeverageAxis] = useState("1, 2, 3, 5, 10");
  const [shocks, setShocks] = useState("-50, -25, -10, 0, 10, 25, 50");
  const [result, setResult] = useState<Sensitivity | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [stale, setStale] = useState(false);
  async function run(e: React.FormEvent) {
    e.preventDefault(); setError(""); setBusy(true);
    try {
      const data = await calculate<Sensitivity>("leverage-sensitivity", {
        equity: Number(equity), gross_exposure: Number(gross), net_exposure: Number(net),
        isolated_collateral: Number(collateral), isolated_side: side,
        collateral_multipliers: axis(collateralAxis), size_multipliers: axis(sizeAxis),
        leverage_levels: axis(leverageAxis), shocks: axis(shocks, 100),
      });
      setResult(data); setStale(false);
    } catch (err) { setError(err instanceof Error ? err.message : "Calculation failed."); }
    finally { setBusy(false); }
  }
  return <Shell title="Leverage Sensitivity Lab">
    <p>Explore collateral, position size, and hypothetical isolated leverage separately under uniform price shocks.</p>
    <form className="card lab-panel" onSubmit={(e) => void run(e)} onChange={() => setStale(true)}>
      <div className="lab-fields">
        <Numeric label="Portfolio equity (USD)" value={equity} onChange={setEquity} min={0} />
        <Numeric label="Gross exposure (USD)" value={gross} onChange={setGross} min={0} />
        <Numeric label="Signed net exposure (USD)" value={net} onChange={setNet} />
        <Numeric label="Isolated collateral (USD)" value={collateral} onChange={setCollateral} min={0} />
        <Field label="Isolated side"><select value={side} onChange={(e) => setSide(e.target.value as "long" | "short")}>
          <option value="long">Long</option><option value="short">Short</option>
        </select></Field>
      </div>
      <h2>Matrix axes</h2>
      <div className="lab-fields">
        <Field label="Collateral multipliers"><input value={collateralAxis} onChange={(e) => setCollateralAxis(e.target.value)} required /></Field>
        <Field label="Position size multipliers"><input value={sizeAxis} onChange={(e) => setSizeAxis(e.target.value)} required /></Field>
        <Field label="Isolated leverage levels"><input value={leverageAxis} onChange={(e) => setLeverageAxis(e.target.value)} required /></Field>
        <Field label="Price shocks (%)"><input value={shocks} onChange={(e) => setShocks(e.target.value)} required /></Field>
      </div>
      <button className="secondary" disabled={busy}>{busy ? "Calculating…" : "Calculate sensitivity"}</button>
      {error && <p role="alert">{error}</p>}
    </form>
    {result && <div aria-live="polite">
      {stale && <p>Inputs changed. Calculate again to refresh the matrices.</p>}
      <Matrix title="Collateral sensitivity" rows={result.collateral} />
      <Matrix title="Position size sensitivity" rows={result.position_size} />
      <Matrix title="Hypothetical isolated leverage" rows={result.isolated_leverage} />
      <section className="card lab-panel"><h2>Assumptions</h2><ul>{result.assumptions.map((a) => <li key={a}>{a}</li>)}</ul></section>
    </div>}
  </Shell>;
}

type Position = { market: string; quantity: string; reference_price: string; category: string };
type Tier = { cap: string; rate: string };
type ReverseResult = {
  effective_max_shock: number; pnl_per_unit_shock: number; baseline_margin: number;
  gross_change_per_unit_shock: number; market_weights: Record<string, number>;
  margin_buffer_non_monotonic: boolean;
  targets: { target: string; status: string; shock: number | null; equity: number | null; margin_buffer: number | null; method: string }[];
  assumptions: string[];
};

export function ReverseStress() {
  const [equity, setEquity] = useState("100000");
  const [positions, setPositions] = useState<Position[]>([
    { market: "BTC", quantity: "1", reference_price: "100000", category: "major" },
    { market: "ETH", quantity: "-10", reference_price: "3000", category: "major" },
  ]);
  const [tiers, setTiers] = useState<Tier[]>([{ cap: "", rate: "5" }]);
  const [vector, setVector] = useState("uniform");
  const [direction, setDirection] = useState("-1");
  const [selector, setSelector] = useState("BTC");
  const [adverse, setAdverse] = useState("adverse");
  const [bound, setBound] = useState("90");
  const [result, setResult] = useState<ReverseResult | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [stale, setStale] = useState(false);
  function editPosition(index: number, key: keyof Position, value: string) {
    setPositions((old) => old.map((p, i) => i === index ? { ...p, [key]: value } : p));
  }
  async function run(e: React.FormEvent) {
    e.preventDefault(); setError(""); setBusy(true);
    try {
      const selection = vector === "uniform" ? { type: "uniform", direction: Number(direction) }
        : vector === "single_market" ? { type: "single_market", market: selector, direction: Number(direction) }
        : vector === "category" ? { type: "category", category: selector, direction: Number(direction) }
        : { type: "directional", adverse: adverse === "adverse" };
      const data = await calculate<ReverseResult>("reverse-stress", {
        equity: Number(equity), max_shock: Number(bound) / 100, vector: selection,
        positions: positions.map((p) => ({ market: p.market.trim(), quantity: Number(p.quantity),
          reference_price: Number(p.reference_price), category: p.category.trim() || null })),
        margin_tiers: tiers.map((t) => ({ up_to: t.cap === "" ? null : Number(t.cap), rate: Number(t.rate) / 100 })),
      });
      setResult(data); setStale(false);
    } catch (err) { setError(err instanceof Error ? err.message : "Calculation failed."); }
    finally { setBusy(false); }
  }
  return <Shell title="Reverse Stress Testing">
    <p>Find the first shock magnitude that reaches an equity loss or exhausts the hypothetical margin buffer.</p>
    <form className="card lab-panel" onSubmit={(e) => void run(e)} onChange={() => setStale(true)}>
      <div className="lab-fields">
        <Numeric label="Starting equity (USD)" value={equity} onChange={setEquity} min={0} />
        <Numeric label="Maximum shock magnitude (%)" value={bound} onChange={setBound} min={0} max={1000} />
        <Field label="Shock vector"><select value={vector} onChange={(e) => {
          setVector(e.target.value);
          setSelector(e.target.value === "category" ? "major" : "BTC");
        }}>
          <option value="uniform">Uniform</option><option value="single_market">Single market</option>
          <option value="category">Category</option><option value="directional">Directional by net position</option>
        </select></Field>
        {vector === "single_market" || vector === "category" ? <Field label={vector === "category" ? "Category" : "Market"}>
          <input required value={selector} onChange={(e) => setSelector(e.target.value)} />
        </Field> : null}
        {vector === "directional" ? <Field label="Direction"><select value={adverse} onChange={(e) => setAdverse(e.target.value)}>
          <option value="adverse">Against net positions</option><option value="favorable">With net positions</option>
        </select></Field> : <Field label="Price direction"><select value={direction} onChange={(e) => setDirection(e.target.value)}>
          <option value="-1">Down</option><option value="1">Up</option>
        </select></Field>}
      </div>
      <h2>Positions</h2>
      {positions.map((p, i) => <div className="lab-fields lab-edit-row" key={i}>
        <Field label={`Market ${i + 1}`}><input required value={p.market} onChange={(e) => editPosition(i, "market", e.target.value)} /></Field>
        <Numeric label={`Quantity ${i + 1}`} value={p.quantity} onChange={(v) => editPosition(i, "quantity", v)} />
        <Numeric label={`Reference price ${i + 1}`} value={p.reference_price} onChange={(v) => editPosition(i, "reference_price", v)} min={0} />
        <Field label={`Category ${i + 1}`}><input value={p.category} onChange={(e) => editPosition(i, "category", e.target.value)} /></Field>
        <button type="button" className="secondary" disabled={positions.length === 1} onClick={() => {
          setPositions(positions.filter((_, j) => i !== j)); setStale(true);
        }}>Remove position</button>
      </div>)}
      <button type="button" className="secondary" onClick={() => {
        setPositions([...positions, { market: "", quantity: "", reference_price: "", category: "" }]); setStale(true);
      }}>Add position</button>
      <h2>Hypothetical margin tiers</h2>
      <p>Enter cumulative gross exposure caps and marginal rates. Leave the final cap empty.</p>
      {tiers.map((t, i) => <div className="lab-fields lab-edit-row" key={i}>
        <Field label={`Tier ${i + 1} cap (USD)`}><input type="number" min="0" step="any" value={t.cap}
          onChange={(e) => setTiers(tiers.map((x, j) => i === j ? { ...x, cap: e.target.value } : x))} /></Field>
        <Numeric label={`Tier ${i + 1} rate (%)`} value={t.rate} min={0} max={100}
          onChange={(v) => setTiers(tiers.map((x, j) => i === j ? { ...x, rate: v } : x))} />
        <button className="secondary" type="button" disabled={tiers.length === 1} onClick={() => {
          setTiers(tiers.filter((_, j) => i !== j)); setStale(true);
        }}>Remove tier</button>
      </div>)}
      <button className="secondary" type="button" onClick={() => {
        setTiers([...tiers, { cap: "", rate: "" }]); setStale(true);
      }}>Add tier</button>
      <button className="secondary lab-run" disabled={busy}>{busy ? "Solving…" : "Find stress targets"}</button>
      {error && <p role="alert">{error}</p>}
    </form>
    {result && <section className="card lab-panel" aria-live="polite">
      <h2>Stress targets</h2>
      {stale && <p>Inputs changed. Find targets again to refresh results.</p>}
      <p>Effective bound {percent(result.effective_max_shock)} · Baseline margin {money(result.baseline_margin)} · P&L per unit shock {money(result.pnl_per_unit_shock)}</p>
      <p>Margin buffer path: {result.margin_buffer_non_monotonic ? "non monotonic" : "monotonic or flat"}</p>
      <div className="table-wrap"><table className="table"><thead><tr><th>Target</th><th>Status</th><th>Shock</th><th>Equity</th><th>Buffer</th><th>Method</th></tr></thead>
        <tbody>{result.targets.map((t) => <tr key={t.target}><th scope="row">{t.target}</th><td>{t.status.replaceAll("_", " ")}</td>
          <td>{t.shock === null ? "—" : percent(t.shock)}</td><td>{t.equity === null ? "—" : money(t.equity)}</td>
          <td>{t.margin_buffer === null ? "—" : money(t.margin_buffer)}</td><td>{t.method.replaceAll("_", " ")}</td></tr>)}</tbody></table></div>
      <h3>Market directions</h3>
      <ul>{Object.entries(result.market_weights).map(([market, weight]) => <li key={market}>{market} · {weight > 0 ? "up" : weight < 0 ? "down" : "unchanged"}</li>)}</ul>
      <h3>Assumptions</h3><ul>{result.assumptions.map((a) => <li key={a}>{a}</li>)}</ul>
    </section>}
  </Shell>;
}
