"use client";
import {
  Activity,
  BarChart3,
  BookOpen,
  ChevronDown,
  CircleHelp,
  Clock3,
  FlaskConical,
  Gauge,
  Layers3,
  Menu,
  Moon,
  Search,
  Settings2,
  ShieldCheck,
  Sun,
  WalletCards,
  X,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useRouter } from "next/navigation";
import Link from "next/link";

type FileRef = { path: string; bytes: number; sha256?: string };
type Discovery = {
  repository: string;
  revision: string;
  positions: FileRef[];
  account_values: FileRef[];
  candles_1m: FileRef[];
  source_url: string;
  note: string;
};
type PositionResult = {
  market: string;
  quantity: number;
  baseline_price: number;
  stressed_price: number;
  shock: number;
  baseline_notional: number;
  stressed_notional: number;
  pnl_change: number;
  baseline_unrealized_pnl: number;
  stressed_unrealized_pnl: number;
  liquidation_distance_pct: number | null;
};
type Result = {
  baseline_gross: number;
  stressed_gross: number;
  net_exposure: number;
  pnl_change: number;
  pnl_change_pct_equity: number | null;
  baseline_equity: number | null;
  stressed_equity: number | null;
  positions: PositionResult[];
  market_pnl: Record<string, number>;
  equity_scope: string;
  assumptions: string[];
};
type SnapshotSummary = {
  date: string;
  position_count: number;
  account_count: number;
  market_count: number;
  gross_exposure: number;
  net_exposure: number;
  long_exposure: number;
  short_exposure: number;
  estimated_unrealized_pnl: number;
  equity: number | null;
  equity_note: string;
  reference_price_note: string;
};
type SnapshotPosition = {
  account: string;
  market: string;
  venue: string;
  size: number;
  entry_price: number;
  source_notional: number;
  estimated_reference_price: number | null;
  estimated_unrealized_pnl: number | null;
  liquidation_price: number | null;
  leverage_type: string;
  leverage: number | null;
  account_mode: string;
  price_provenance: string;
};
type SnapshotAccount = {
  account: string;
  position_count: number;
  market_count: number;
  gross_exposure: number;
  net_exposure: number;
  long_exposure: number;
  short_exposure: number;
  estimated_unrealized_pnl: number;
};
const API_URL =
  process.env.NEXT_PUBLIC_STRESSLAB_API_URL ?? "http://127.0.0.1:8787";
const nav = [
  { label: "Risk overview", icon: Activity, group: "WORKSPACE" },
  { label: "Account explorer", icon: WalletCards },
  { label: "Position explorer", icon: Layers3 },
  { label: "Market analytics", icon: BarChart3 },
  { label: "Scenario workspace", icon: FlaskConical, group: "ANALYSIS" },
  { label: "Historical replay", icon: Clock3 },
  { label: "Leverage lab", icon: Gauge },
];
const fmt = (v: number | undefined | null, d = 0) =>
  v == null || !Number.isFinite(v)
    ? "—"
    : new Intl.NumberFormat("en-US", {
        maximumFractionDigits: d,
        minimumFractionDigits: d,
      }).format(v);
function money(v: number | undefined | null, d = 0) {
  return v == null || !Number.isFinite(v)
    ? "—"
    : `${v < 0 ? "−" : ""}$${fmt(Math.abs(v), d)}`;
}
async function fetchDiscovery(): Promise<Discovery> {
  const r = await fetch(`${API_URL}/api/v1/dataset/discover`);
  if (!r.ok) throw new Error(`API returned ${r.status}`);
  return r.json() as Promise<Discovery>;
}
function IconButton({
  children,
  label,
  onClick,
  className = "",
}: {
  children: React.ReactNode;
  label: string;
  onClick: () => void;
  className?: string;
}) {
  return (
    <button
      className={`iconbtn ${className}`.trim()}
      aria-label={label}
      title={label}
      onClick={onClick}
    >
      {children}
    </button>
  );
}
export default function Home() {
  const router = useRouter();
  const [theme, setTheme] = useState<"dark" | "light">("dark"),
    [open, setOpen] = useState(false),
    [section, setSection] = useState("Risk overview"),
    [snapshot, setSnapshot] = useState(""),
    [discovery, setDiscovery] = useState<Discovery | null>(null),
    [loading, setLoading] = useState(false),
    [error, setError] = useState(""),
    [modal, setModal] = useState(false),
    [result, setResult] = useState<Result | null>(null),
    [simError, setSimError] = useState(""),
    [busy, setBusy] = useState(false),
    [ingesting, setIngesting] = useState(false),
    [ingestMessage, setIngestMessage] = useState(""),
    [historical, setHistorical] = useState<SnapshotSummary | null>(null),
    [historicalPositions, setHistoricalPositions] = useState<
      SnapshotPosition[]
    >([]),
    [historicalAccounts, setHistoricalAccounts] = useState<SnapshotAccount[]>(
      [],
    ),
    [accountSearch, setAccountSearch] = useState(""),
    [historicalLoading, setHistoricalLoading] = useState(false);
  const [positions, setPositions] = useState([
    { market: "BTC", size: "", entry: "", reference: "", shock: "-10" },
  ]);
  const [reportDraft, setReportDraft] = useState<object | null>(null);
  useEffect(() => {
    document.documentElement.classList.toggle("light", theme === "light");
  }, [theme]);
  useEffect(() => {
    let active = true;
    void fetchDiscovery()
      .then((data) => {
        if (!active) return;
        setDiscovery(data);
        const dates = data.positions
          .map((f) => f.path.match(/\d{4}-\d{2}-\d{2}/)?.[0])
          .filter((d): d is string => Boolean(d))
          .sort();
        setSnapshot(dates.at(0) ?? "");
      })
      .catch((e) => {
        if (active)
          setError(
            e instanceof Error ? e.message : "Could not connect to local API",
          );
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, []);
  async function discover() {
    setLoading(true);
    setError("");
    try {
      const data = await fetchDiscovery();
      setDiscovery(data);
      if (!snapshot) {
        const dates = data.positions
          .map((f) => f.path.match(/\d{4}-\d{2}-\d{2}/)?.[0])
          .filter((d): d is string => Boolean(d))
          .sort();
        setSnapshot(dates.at(-1) ?? "");
      }
    } catch (e) {
      setError(
        e instanceof Error ? e.message : "Could not connect to local API",
      );
    } finally {
      setLoading(false);
    }
  }
  const selectedFile = useMemo(
    () => discovery?.positions.find((f) => f.path.includes(snapshot)),
    [discovery, snapshot],
  );
  const selectedAccountFile = useMemo(
    () => discovery?.account_values.find((f) => f.path.includes(snapshot)),
    [discovery, snapshot],
  );
  const selectedCandleFile = useMemo(
    () => discovery?.candles_1m.find((f) => f.path.includes(snapshot)),
    [discovery, snapshot],
  );
  async function loadHistorical() {
    if (!snapshot) return;
    setHistoricalLoading(true);
    setIngestMessage("");
    try {
      const [sr, pr] = await Promise.all([
        fetch(`${API_URL}/api/v1/snapshots/${snapshot}/summary`),
        fetch(`${API_URL}/api/v1/snapshots/${snapshot}/positions?limit=100`),
      ]);
      if (!sr.ok) throw new Error(await sr.text());
      if (!pr.ok) throw new Error(await pr.text());
      const summary = (await sr.json()) as SnapshotSummary;
      const page = (await pr.json()) as { items: SnapshotPosition[] };
      setHistorical(summary);
      setHistoricalPositions(page.items);
      setResult(null);
      setIngestMessage(
        `Loaded ${fmt(summary.position_count)} historical positions across ${fmt(summary.account_count)} accounts.`,
      );
    } catch (e) {
      setHistorical(null);
      setHistoricalPositions([]);
      setIngestMessage(
        e instanceof Error
          ? e.message
          : "Could not load local snapshot analytics.",
      );
    } finally {
      setHistoricalLoading(false);
    }
  }
  async function searchHistoricalAccounts() {
    if (!snapshot) return;
    setHistoricalLoading(true);
    try {
      const params = new URLSearchParams({ limit: "25" });
      if (accountSearch.trim()) params.set("account", accountSearch.trim());
      const r = await fetch(
        `${API_URL}/api/v1/snapshots/${snapshot}/accounts?${params}`,
      );
      if (!r.ok) throw new Error(await r.text());
      const body = (await r.json()) as {
        items: SnapshotAccount[];
        total: number;
      };
      setHistoricalAccounts(body.items);
      setIngestMessage(
        `Showing ${body.items.length} of ${fmt(body.total)} matching accounts. Account equity is unavailable.`,
      );
    } catch (e) {
      setIngestMessage(
        e instanceof Error ? e.message : "Account query failed.",
      );
    } finally {
      setHistoricalLoading(false);
    }
  }
  async function run() {
    setBusy(true);
    setSimError("");
    setResult(null);
    try {
      const ps = positions.map((p) => ({
        market: p.market.trim().toUpperCase(),
        size: Number(p.size),
        entry_price: Number(p.entry),
        reference_price: Number(p.reference),
      }));
      const shocks = Object.fromEntries(
        positions.map((p) => [
          p.market.trim().toUpperCase(),
          Number(p.shock) / 100,
        ]),
      );
      const r = await fetch(`${API_URL}/api/v1/simulations`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ positions: ps, shocks }),
      });
      const body = await r.json();
      if (!r.ok) throw new Error(body);
      setResult(body as Result);
      setReportDraft({ positions: ps, shocks });
    } catch (e) {
      setSimError(
        typeof e === "string"
          ? e
          : e instanceof Error
            ? e.message
            : "Simulation failed. Is the local API running?",
      );
    } finally {
      setBusy(false);
    }
  }
  async function ingestSelected() {
    const files = [
      selectedFile,
      selectedAccountFile,
      selectedCandleFile,
    ].filter((f): f is FileRef => Boolean(f));
    if (!files.length) return;
    setIngesting(true);
    setIngestMessage("");
    try {
      const imported: string[] = [];
      for (const file of files) {
        const r = await fetch(`${API_URL}/api/v1/dataset/download`, {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ path: file.path, sha256: file.sha256 }),
        });
        const body = await r.json();
        if (!r.ok)
          throw new Error(
            typeof body === "string" ? body : JSON.stringify(body),
          );
        imported.push(
          `${body.path}: ${fmt(body.rows)} rows, checksum and schema verified`,
        );
      }
      setIngestMessage(imported.join(" · "));
    } catch (e) {
      setIngestMessage(
        e instanceof Error
          ? e.message
          : "Download failed. Is the local API running?",
      );
    } finally {
      setIngesting(false);
    }
  }
  return (
    <div className="app">
      <aside className={`sidebar ${open ? "open" : ""}`}>
        <div className="brand">
          <span className="brandmark">S</span>
          <span>stresslab</span>
        </div>
        <div className="group">OVERVIEW</div>
        {nav.map((item, i) => (
          <div key={item.label}>
            {item.group && i > 0 && <div className="group">{item.group}</div>}
            {item.label === "Leverage lab" || item.label === "Scenario workspace" ? (
              <Link className="nav" href={item.label === "Leverage lab" ? "/leverage" : "/stress-test"}>
                <item.icon aria-hidden="true" />
                <span>{item.label}</span>
              </Link>
            ) : <button
              className={`nav ${section === item.label ? "active" : ""}`}
              onClick={() => {
                setSection(item.label);
                setOpen(false);
              }}
            >
              <item.icon aria-hidden="true" />
              <span>{item.label}</span>
            </button>}
          </div>
        ))}
        <Link className="nav" href="/reverse-stress">
          <Activity aria-hidden="true" />
          <span>Reverse stress</span>
        </Link>
        <Link className="nav" href="/compare">
          <BarChart3 aria-hidden="true" />
          <span>Compare scenarios</span>
        </Link>
        <div className="side-bottom">
          <Link className="nav" href="/reports">
            <BookOpen />
            <span>Reports</span>
          </Link>
          <button className="nav" onClick={() => setSection("Settings")}>
            <Settings2 />
            <span>Settings</span>
          </button>
          <button className="nav" onClick={() => setSection("Documentation")}>
            <BookOpen />
            <span>Methodology</span>
          </button>
          <div className="group" style={{ paddingTop: 20 }}>
            DATA SOURCE
          </div>
          <div className="nav" style={{ fontSize: 10, cursor: "default" }}>
            <span className="dot" />
            <span>Hugging Face · Reservoir</span>
          </div>
        </div>
      </aside>
      <main className="main">
        <header className="topbar">
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <IconButton
              label="Open navigation"
              onClick={() => setOpen(!open)}
              className="mobile-menu"
            >
              <Menu />
            </IconButton>
            <span className="crumb">
              StressLab{" "}
              <span style={{ color: "#536172", margin: "0 8px" }}>/</span>{" "}
              <b>{section}</b>
            </span>
          </div>
          <div className="top-actions">
            <select
              className="select"
              aria-label="Historical snapshot"
              value={snapshot}
              onChange={(e) => setSnapshot(e.target.value)}
            >
              <option value="">Select snapshot</option>
              {discovery?.positions.map((f) => {
                const date = f.path.match(/\d{4}-\d{2}-\d{2}/)?.[0];
                return date ? (
                  <option key={f.path} value={date}>
                    {date}
                  </option>
                ) : null;
              })}
            </select>
            <IconButton
              label={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
              onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
            >
              {theme === "dark" ? <Sun /> : <Moon />}
            </IconButton>
            <IconButton
              label="Help and methodology"
              onClick={() => setSection("Methodology")}
            >
              <CircleHelp />
            </IconButton>
          </div>
        </header>
        <section className="content">
          <div className="headline">
            <div>
              <div className="eyebrow">PORTFOLIO RISK MONITOR</div>
              <h1>Risk overview</h1>
              <div className="sub">
                Historical exposure analysis · Hyperliquid perpetuals
              </div>
            </div>
            <div className="toolbar">
              <span className="status">
                <span className="dot" />
                {discovery ? "SOURCE CONNECTED" : "CONNECTING TO SOURCE"}
              </span>
              <button
                className="secondary"
                onClick={() => void discover()}
                disabled={loading}
              >
                {loading ? "Checking…" : "Refresh data"}
              </button>
            </div>
          </div>
          <div className="row kpis">
            {[
              [
                "ACCOUNT EQUITY",
                result?.stressed_equity ?? historical?.equity,
                "Collateral scope unverified",
              ],
              [
                "GROSS EXPOSURE",
                result?.stressed_gross ?? historical?.gross_exposure,
                result ? "Stressed scenario notional" : "Historical source notional",
              ],
              [
                "NET EXPOSURE",
                result?.net_exposure ?? historical?.net_exposure,
                result ? "Baseline signed exposure" : "Signed market exposure",
              ],
              [
                result ? "SCENARIO P&L" : "ESTIMATED UNREALIZED P&L",
                result?.pnl_change ?? historical?.estimated_unrealized_pnl,
                result ? "Incremental shock P&L" : "Snapshot estimate",
              ],
              [
                "EFFECTIVE LEVERAGE",
                result?.stressed_equity && result.stressed_equity > 0
                  ? result.stressed_gross / result.stressed_equity
                  : null,
                "Requires verified equity",
              ],
            ].map(([label, value, foot]) => (
              <div className="card kpi" key={String(label)}>
                <div className="kpi-label">{label}</div>
                <div className="kpi-value">
                  {typeof value === "number" ? money(value) : "—"}
                </div>
                <div className="kpi-foot">{foot}</div>
              </div>
            ))}
          </div>
          <div className="row main-grid">
            <div className="card">
              <div className="card-head">
                <div>
                  <div className="card-title">Portfolio stress profile</div>
                  <div className="card-caption">
                    Scenario outcome by market · signed incremental P&amp;L
                  </div>
                </div>
                <button className="secondary" onClick={() => setModal(true)}>
                  Configure scenario{" "}
                  <ChevronDown size={13} style={{ verticalAlign: "middle" }} />
                </button>
              </div>
              {result && result.positions.length ? (
                <div
                  className="chart"
                  role="img"
                  aria-label="Horizontal bars of scenario P and L by market"
                >
                  <svg viewBox="0 0 720 195" preserveAspectRatio="none">
                    {result.positions.slice(0, 8).map((p, i) => {
                      const max = Math.max(
                        1,
                        ...result.positions.map((v) => Math.abs(v.pnl_change)),
                      );
                      const y = 18 + i * 22;
                      const mid = 360,
                        w = (Math.abs(p.pnl_change) / max) * 235;
                      return (
                        <g key={p.market}>
                          <text x="0" y={y + 11} className="chart-label" fontSize="10">
                            {p.market}
                          </text>
                          <line
                            x1={mid}
                            x2={mid}
                            y1="7"
                            y2="190"
                            stroke="var(--line)"
                            strokeWidth="1"
                          />
                          <rect
                            x={p.pnl_change < 0 ? mid - w : mid}
                            y={y}
                            width={w}
                            height="12"
                            rx="2"
                            fill={p.pnl_change < 0 ? "#df7180" : "#49c997"}
                          />
                          <text x="620" y={y + 10} className="chart-label" fontSize="10">
                            {money(p.pnl_change, 0)}
                          </text>
                        </g>
                      );
                    })}
                  </svg>
                </div>
              ) : (
                <div className="empty">
                  <div>
                    <strong>
                      {error
                        ? "Local analytics API unavailable"
                        : "No portfolio data loaded"}
                    </strong>
                    {error
                      ? error
                      : "Select a snapshot and load source data, or define positions in a scenario to calculate exposure."}
                  </div>
                </div>
              )}
              <div className="legend">
                <span>
                  <i className="key" /> Positive contribution
                </span>
                <span>
                  <i className="key2" style={{ background: "#df7180" }} />{" "}
                  Negative contribution
                </span>
                <span style={{ marginLeft: "auto" }}>
                  Instantaneous shock · no liquidation modeling
                </span>
              </div>
            </div>
            <div className="card">
              <div className="card-head">
                <div>
                  <div className="card-title">Exposure composition</div>
                  <div className="card-caption">
                    By side · absolute notional weights
                  </div>
                </div>
                <button className="iconbtn" aria-label="Exposure details">
                  <Search size={14} />
                </button>
              </div>
              {result ? (
                <div className="allocation">
                  <div className="allocrow">
                    <span>Long</span>
                    <div className="bar">
                      <div
                        className="fill"
                        style={{
                          width: `${result.baseline_gross ? Math.max(0, Math.min(100, (result.positions.filter((p) => p.quantity > 0).reduce((s, p) => s + p.baseline_notional, 0) / result.baseline_gross) * 100)) : 0}%`,
                        }}
                      />
                    </div>
                    <span className="pct">
                      {money(
                        result.positions
                          .filter((p) => p.quantity > 0)
                          .reduce((s, p) => s + p.baseline_notional, 0),
                      )}
                    </span>
                  </div>
                  <div className="allocrow">
                    <span>Short</span>
                    <div className="bar">
                      <div
                        className="fill short"
                        style={{
                          width: `${result.baseline_gross ? Math.max(0, Math.min(100, (result.positions.filter((p) => p.quantity < 0).reduce((s, p) => s + p.baseline_notional, 0) / result.baseline_gross) * 100)) : 0}%`,
                        }}
                      />
                    </div>
                    <span className="pct">
                      {money(
                        result.positions
                          .filter((p) => p.quantity < 0)
                          .reduce((s, p) => s + p.baseline_notional, 0),
                      )}
                    </span>
                  </div>
                  <div className="allocrow">
                    <span>Gross</span>
                    <div className="bar">
                      <div className="fill mid" style={{ width: "100%" }} />
                    </div>
                    <span className="pct">{money(result.baseline_gross)}</span>
                  </div>
                  <div className="footnote" style={{ padding: "12px 0 0" }}>
                    From user-entered positions. No historical account state
                    inferred.
                  </div>
                </div>
              ) : (
                <div className="empty">
                  <div>
                    <strong>Awaiting an analyzed portfolio</strong>Composition
                    is computed from included position notionals.
                  </div>
                </div>
              )}
            </div>
          </div>
          {historical && (
            <div className="card" style={{ marginTop: 14 }}>
              <div className="card-head">
                <div>
                  <div className="card-title">Historical account explorer</div>
                  <div className="card-caption">
                    Ranked by gross source notional · account equity unavailable
                  </div>
                </div>
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    void searchHistoricalAccounts();
                  }}
                  style={{ display: "flex", gap: 8 }}
                >
                  <input
                    className="select"
                    aria-label="Search account address"
                    placeholder="Search address"
                    value={accountSearch}
                    onChange={(e) => setAccountSearch(e.target.value)}
                  />
                  <button
                    className="secondary"
                    type="submit"
                    disabled={historicalLoading}
                  >
                    Search
                  </button>
                </form>
              </div>
              {historicalAccounts.length > 0 ? (
                <div className="table-wrap">
                  <table className="table">
                    <thead>
                      <tr>
                        <th>Wallet</th>
                        <th>Positions</th>
                        <th>Markets</th>
                        <th>Gross</th>
                        <th>Net</th>
                        <th>Long</th>
                        <th>Short</th>
                        <th>Est. uPnL</th>
                      </tr>
                    </thead>
                    <tbody>
                      {historicalAccounts.map((a) => (
                        <tr key={a.account}>
                          <td
                            title={a.account}
                          >{`${a.account.slice(0, 6)}…${a.account.slice(-4)}`}</td>
                          <td>{fmt(a.position_count)}</td>
                          <td>{fmt(a.market_count)}</td>
                          <td>{money(a.gross_exposure)}</td>
                          <td>{money(a.net_exposure)}</td>
                          <td>{money(a.long_exposure)}</td>
                          <td>{money(a.short_exposure)}</td>
                          <td>{money(a.estimated_unrealized_pnl)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : (
                <div className="empty">
                  <div>
                    <strong>Search accounts in this snapshot</strong>Run a query
                    to rank the highest gross exposures or find a wallet
                    address.
                  </div>
                </div>
              )}
            </div>
          )}
          <div className="row lower-grid">
            <div className="card">
              <div className="card-head">
                <div>
                  <div className="card-title">Positions in scenario</div>
                  <div className="card-caption">
                    Signed quantities · prices in USD
                  </div>
                </div>
                <div className="toolbar">
                  {result && reportDraft && (
                    <button className="secondary" onClick={() => {
                      sessionStorage.setItem("stresslab-report-draft", JSON.stringify({
                        simulation: reportDraft,
                        snapshot_id: "hypothetical",
                        dataset_revision: "user-supplied positions",
                      }));
                      router.push("/reports");
                    }}>
                      Create report
                    </button>
                  )}
                  <button className="secondary" onClick={() => setModal(true)}>
                    Edit positions
                  </button>
                </div>
              </div>
              {result ? (
                <div className="table-wrap">
                  <table className="table">
                    <thead>
                      <tr>
                        <th>Market</th>
                        <th>Side</th>
                        <th>Quantity</th>
                        <th>Reference</th>
                        <th>Shock</th>
                        <th>Δ P&amp;L</th>
                        <th>Liquidation distance</th>
                      </tr>
                    </thead>
                    <tbody>
                      {result.positions.map((p, i) => (
                        <tr key={`${p.market}-${i}`}>
                          <td>{p.market}</td>
                          <td>
                            <span className="pill">
                              {p.quantity < 0 ? "SHORT" : "LONG"}
                            </span>
                          </td>
                          <td>{fmt(p.quantity, 4)}</td>
                          <td>{money(p.baseline_price, 2)}</td>
                          <td className={p.shock < 0 ? "down" : "up"}>
                            {fmt(p.shock * 100, 1)}%
                          </td>
                          <td className={p.pnl_change < 0 ? "down" : "up"}>
                            {money(p.pnl_change, 2)}
                          </td>
                          <td>
                            {p.liquidation_distance_pct === null
                              ? "Unavailable"
                              : `${fmt(p.liquidation_distance_pct, 1)}%`}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : historicalPositions.length ? (
                <div className="table-wrap">
                  <table className="table">
                    <thead>
                      <tr>
                        <th>Account</th>
                        <th>Market</th>
                        <th>Venue</th>
                        <th>Side</th>
                        <th>Quantity</th>
                        <th>Entry</th>
                        <th>Est. reference</th>
                        <th>Notional</th>
                        <th>Est. uPnL</th>
                        <th>Leverage</th>
                      </tr>
                    </thead>
                    <tbody>
                      {historicalPositions.map((p, i) => (
                        <tr key={`${p.account}-${p.market}-${i}`}>
                          <td
                            title={p.account}
                          >{`${p.account.slice(0, 6)}…${p.account.slice(-4)}`}</td>
                          <td>{p.market}</td>
                          <td>{p.venue ?? "Unavailable"}</td>
                          <td>
                            <span className="pill">
                              {p.size < 0 ? "SHORT" : "LONG"}
                            </span>
                          </td>
                          <td>{fmt(p.size, 4)}</td>
                          <td>{money(p.entry_price, 2)}</td>
                          <td>{money(p.estimated_reference_price, 2)}</td>
                          <td>{money(p.source_notional)}</td>
                          <td>{money(p.estimated_unrealized_pnl, 2)}</td>
                          <td>
                            {p.leverage
                              ? `${p.leverage}× ${p.leverage_type}`
                              : "—"}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : (
                <div className="empty">
                  <div>
                    <strong>No positions in view</strong>Load a real snapshot or
                    add positions to a scenario.
                  </div>
                </div>
              )}
              <div className="footnote">
                {historicalPositions.length
                  ? "Showing first 100 rows. Current reference price is inferred from source notional and size, not an exchange mark."
                  : "Baseline prices are user supplied until a validated snapshot mark or completed candle is ingested."}
              </div>
            </div>
            <div className="card">
              <div className="card-head">
                <div>
                  <div className="card-title">
                    Data quality &amp; model coverage
                  </div>
                  <div className="card-caption">
                    Scope and calculation constraints
                  </div>
                </div>
                <ShieldCheck size={15} color="#77c9a5" />
              </div>
              <div className="risk-list">
                <div className="risk-item">
                  <span className={`risk-icon ${discovery ? "ok" : ""}`}>
                    {discovery ? "✓" : "!"}
                  </span>
                  <div>
                    <div className="risk-name">Dataset source</div>
                    <div className="risk-detail">
                      {discovery
                        ? `${discovery.positions.length} position snapshots discovered`
                        : error || "Discovering Hugging Face repository…"}
                    </div>
                  </div>
                </div>
                <div className="risk-item">
                  <span className="risk-icon">!</span>
                  <div>
                    <div className="risk-name">Collateral scope</div>
                    <div className="risk-detail">
                      Not verified · equity and leverage withheld
                    </div>
                  </div>
                </div>
                <div className="risk-item">
                  <span className="risk-icon">!</span>
                  <div>
                    <div className="risk-name">Liquidation estimates</div>
                    <div className="risk-detail">
                      Reported threshold distance only; no execution
                    </div>
                  </div>
                </div>
                <div className="risk-item">
                  <span className="risk-icon ok">✓</span>
                  <div>
                    <div className="risk-name">
                      Selected positions partition
                    </div>
                    <div className="risk-detail">
                      {selectedFile
                        ? `${selectedFile.path} · ${fmt(selectedFile.bytes / 1e6, 1)} MB`
                        : "Choose an available snapshot"}
                    </div>
                  </div>
                </div>
              </div>
              <div
                style={{
                  padding: "0 15px 12px",
                  display: "flex",
                  alignItems: "center",
                  gap: 8,
                  flexWrap: "wrap",
                }}
              >
                <button
                  className="secondary"
                  disabled={!selectedFile || ingesting}
                  onClick={() => void ingestSelected()}
                >
                  {ingesting
                    ? "Downloading and validating…"
                    : "Ingest selected date"}
                </button>
                <button
                  className="secondary"
                  disabled={!snapshot || historicalLoading}
                  onClick={() => void loadHistorical()}
                >
                  {historicalLoading
                    ? "Querying local Parquet…"
                    : "Load historical analytics"}
                </button>
                <span className="sub" role="status">
                  {ingestMessage}
                </span>
              </div>
              {historical && (
                <div className="footnote" role="status">
                  Loaded {fmt(historical.position_count)} positions ·{" "}
                  {fmt(historical.account_count)} accounts ·{" "}
                  {fmt(historical.market_count)} markets.{" "}
                  {historical.equity_note} {historical.reference_price_note}
                </div>
              )}
              <div className="footnote">
                Downloads the date-matched positions, account values, and
                one-minute candles; verifies source SHA-256 where provided,
                inspects actual Parquet schema with DuckDB, and saves raw files
                under data/raw.{" "}
                {discovery?.note ??
                  "Dataset discovery uses the Hugging Face repository API."}{" "}
                <a
                  href={
                    discovery?.source_url ??
                    "https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir"
                  }
                  target="_blank"
                  rel="noreferrer"
                  style={{ color: "#7bc9b5" }}
                >
                  Dataset details ↗
                </a>
              </div>
            </div>
          </div>
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              padding: "15px 2px",
              color: "#69788a",
              fontSize: 9,
            }}
          >
            <span>StressLab · Research-grade scenario analysis</span>
            <span>
              Frozen positions · No trade execution · Not a liquidation forecast
            </span>
          </div>
        </section>
      </main>
      {modal && (
        <div
          className="modal-back"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) setModal(false);
          }}
        >
          <section
            className="modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="scenario-title"
          >
            <div className="card-head">
              <div>
                <div className="card-title" id="scenario-title">
                  Scenario workspace
                </div>
                <div className="card-caption">
                  Define frozen positions and instantaneous market shocks
                </div>
              </div>
              <IconButton
                label="Close scenario workspace"
                onClick={() => setModal(false)}
              >
                <X />
              </IconButton>
            </div>
            <div className="modal-body">
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  marginBottom: 12,
                }}
              >
                <span className="sub">Positions</span>
                <button
                  className="secondary"
                  onClick={() =>
                    setPositions([
                      ...positions,
                      {
                        market: "",
                        size: "",
                        entry: "",
                        reference: "",
                        shock: "0",
                      },
                    ])
                  }
                >
                  + Add position
                </button>
              </div>
              {positions.map((p, i) => (
                <div className="formgrid" key={i} style={{ marginBottom: 12 }}>
                  <label className="field">
                    Market
                    <input
                      aria-label={`Position ${i + 1} market`}
                      value={p.market}
                      onChange={(e) =>
                        setPositions(
                          positions.map((x, j) =>
                            j === i ? { ...x, market: e.target.value } : x,
                          ),
                        )
                      }
                      placeholder="BTC"
                    />
                  </label>
                  <label className="field">
                    Signed quantity
                    <input
                      aria-label={`Position ${i + 1} signed quantity`}
                      type="number"
                      step="any"
                      value={p.size}
                      onChange={(e) =>
                        setPositions(
                          positions.map((x, j) =>
                            j === i ? { ...x, size: e.target.value } : x,
                          ),
                        )
                      }
                      placeholder="e.g. 0.5 or -0.5"
                    />
                  </label>
                  <label className="field">
                    Entry price (USD)
                    <input
                      aria-label={`Position ${i + 1} entry price`}
                      type="number"
                      min="0"
                      step="any"
                      value={p.entry}
                      onChange={(e) =>
                        setPositions(
                          positions.map((x, j) =>
                            j === i ? { ...x, entry: e.target.value } : x,
                          ),
                        )
                      }
                    />
                  </label>
                  <label className="field">
                    Reference price (USD)
                    <input
                      aria-label={`Position ${i + 1} reference price`}
                      type="number"
                      min="0"
                      step="any"
                      value={p.reference}
                      onChange={(e) =>
                        setPositions(
                          positions.map((x, j) =>
                            j === i ? { ...x, reference: e.target.value } : x,
                          ),
                        )
                      }
                    />
                  </label>
                  <label className="field">
                    Price shock (%)
                    <input
                      aria-label={`Position ${i + 1} price shock percent`}
                      type="number"
                      min="-99.99"
                      max="1000"
                      step="any"
                      value={p.shock}
                      onChange={(e) =>
                        setPositions(
                          positions.map((x, j) =>
                            j === i ? { ...x, shock: e.target.value } : x,
                          ),
                        )
                      }
                    />
                  </label>
                  {positions.length > 1 && (
                    <button
                      className="secondary"
                      style={{ alignSelf: "end", justifySelf: "start" }}
                      onClick={() =>
                        setPositions(positions.filter((_, j) => j !== i))
                      }
                    >
                      Remove
                    </button>
                  )}
                </div>
              ))}
              <div className="sub" style={{ margin: "12px 0" }}>
                Equity is withheld unless collateral scope is verified. This
                workspace accepts positions entered here; no account data is
                presumed.
              </div>
              {simError && (
                <div role="alert" className="down" style={{ marginBottom: 12 }}>
                  {simError}
                </div>
              )}
              {result && (
                <div
                  className="response"
                  role="status"
                >{`Incremental P&L  ${money(result.pnl_change, 2)}\nBaseline gross  ${money(result.baseline_gross, 2)}\nStressed gross  ${money(result.stressed_gross, 2)}\nEquity  ${result.equity_scope}\n\n${result.assumptions.join("\n")}`}</div>
              )}
              <div
                className="toolbar"
                style={{ justifyContent: "flex-end", marginTop: 14 }}
              >
                <button className="secondary" onClick={() => setModal(false)}>
                  Close
                </button>
                <button
                  className="primary"
                  onClick={() => void run()}
                  disabled={busy}
                >
                  {busy ? "Calculating…" : "Run simulation"}
                </button>
              </div>
            </div>
          </section>
        </div>
      )}
    </div>
  );
}
