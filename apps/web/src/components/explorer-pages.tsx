"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { ExplorerLink, useExplorer } from "./app-shell";
import { ExplorerTable } from "./explorer-table";
import { API, explorerPath, formatMoney, getJson, maskWallet, type ExplorerPage, type LocalSnapshot } from "../lib/explorer";

const descriptions = {
  accounts: "Explore wallet exposure and the markets represented in each account.",
  positions: "Browse signed positions in the selected historical snapshot.",
  markets: "Compare exposure and account participation across markets.",
};

export function ExplorerIndex({ resource }: { resource: keyof typeof descriptions }) {
  return <main className="explorer-page">
    <div className="explorer-heading"><p className="eyebrow">Historical explorer</p>
      <h1>{resource[0].toUpperCase() + resource.slice(1)}</h1><p>{descriptions[resource]}</p></div>
    <ExplorerTable resource={resource} />
  </main>;
}

export function ExplorerDetail({ kind, id }: { kind: "account" | "market"; id: string }) {
  const { snapshot, venue } = useExplorer();
  const [result, setResult] = useState<{ key: string; page?: ExplorerPage; error?: string } | null>(null);
  const key = snapshot + venue + kind + id;
  const page = result?.key === key ? result.page : undefined;
  const error = result?.key === key ? result.error : undefined;
  useEffect(() => {
    if (!snapshot) return;
    const controller = new AbortController();
    const query = new URLSearchParams({ [kind]: id, limit: "1" });
    if (venue) query.set("venue", venue);
    void getJson<ExplorerPage>(explorerPath(snapshot, kind === "account" ? "accounts" : "markets", query), controller.signal)
      .then((page) => setResult({ key, page })).catch((e: unknown) => {
        if (!controller.signal.aborted) setResult({ key, error: e instanceof Error ? e.message : "Query failed." });
      });
    return () => controller.abort();
  }, [snapshot, venue, kind, id, key]);
  const row = page?.items[0];
  return <main className="explorer-page">
    <ExplorerLink href={kind === "account" ? "/accounts" : "/markets"} className="back-link">← All {kind}s</ExplorerLink>
    <div className="explorer-heading"><p className="eyebrow">{kind} detail</p>
      <h1>{kind === "account" ? maskWallet(id) : id}</h1>
      <p>Historical exposure for the selected snapshot.</p></div>
    {error && <p role="alert">{error}</p>}
    {row && <section className="explorer-stats" aria-label="Exposure summary">
      {[["Gross exposure", formatMoney(row.gross_exposure)], ["Net exposure", formatMoney(row.net_exposure)],
        ["Positions", row.position_count.toLocaleString()], [kind === "account" ? "Markets" : "Accounts",
          (kind === "account" ? row.market_count : row.account_count).toLocaleString()]].map(([label, value]) =>
        <div className="card" key={label}><span>{label}</span><strong>{value}</strong></div>)}
    </section>}
    {page && !row && <p>No matching {kind} in this snapshot.</p>}
    <h2>Positions</h2>
    <ExplorerTable resource="positions" {...(kind === "account" ? { account: id } : { market: id })} />
  </main>;
}

export function SnapshotsPage() {
  const { snapshot, refreshSnapshots } = useExplorer();
  const [rows, setRows] = useState<LocalSnapshot[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    const controller = new AbortController();
    void getJson<LocalSnapshot[]>("/api/v1/explorer/snapshots", controller.signal).then(setRows)
      .catch((e: unknown) => { if (!controller.signal.aborted) setError(String(e)); });
    return () => controller.abort();
  }, [refreshSnapshots]);
  return <main className="explorer-page">
    <div className="explorer-heading"><p className="eyebrow">Source library</p><h1>Snapshots</h1>
      <p>Local historical position snapshots available to explore.</p></div>
    <section className="card explorer-panel">
      <ExplorerLink href="/data">Discover and download source data →</ExplorerLink>
      {error ? <p role="alert">{error}</p> : rows === null ? <p>Loading snapshots…</p> : rows.length === 0
        ? <p>No local snapshots. Download a positions file from Data.</p>
        : <div className="table-wrap"><table className="table"><thead><tr><th>Date</th><th>Account values</th><th>Explore</th></tr></thead>
          <tbody>{rows.map((row) => <SnapshotRow key={row.date} row={row} selected={snapshot === row.date} />)}</tbody></table></div>}
    </section>
  </main>;
}

function SnapshotRow({ row, selected }: { row: LocalSnapshot; selected: boolean }) {
  return <tr><td>{row.date} {selected && <small>· Selected</small>}</td><td>{row.account_values ? "Available" : "Unavailable"}</td>
    <td><Link className="secondary" href={`/accounts?snapshot=${encodeURIComponent(row.date)}`} onClick={() => {
      localStorage.setItem("stresslab-snapshot", row.date);
      localStorage.removeItem("stresslab-venue");
    }}>Explore</Link></td></tr>;
}

type SourceFile = { path: string; size?: number | null; bytes?: number | null; sha256?: string | null };
type Catalog = { positions: SourceFile[]; account_values: SourceFile[]; candles_1m: SourceFile[] };
export function DataPage() {
  const { refreshSnapshots } = useExplorer();
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  async function discover() {
    setBusy(true); setMessage("");
    try { setCatalog(await getJson<Catalog>("/api/v1/dataset/discover")); setSelected([]); }
    catch (e) { setMessage(String(e)); } finally { setBusy(false); }
  }
  async function download() {
    if (!catalog) return;
    setBusy(true); setMessage("");
    try {
      const files = [...catalog.positions, ...catalog.account_values, ...catalog.candles_1m].filter((f) => selected.includes(f.path));
      for (const file of files) {
        setMessage("Downloading " + file.path);
        const response = await fetch(API + "/api/v1/dataset/download", { method: "POST",
          headers: { "Content-Type": "application/json" }, body: JSON.stringify({ path: file.path, sha256: file.sha256 ?? null }) });
        if (!response.ok) throw new Error(await response.text());
      }
      setMessage(`Downloaded ${files.length} files.`); setSelected([]); refreshSnapshots();
    } catch (e) { setMessage(String(e)); refreshSnapshots(); } finally { setBusy(false); }
  }
  return <main className="explorer-page"><div className="explorer-heading"><p className="eyebrow">Source library</p>
    <h1>Data</h1><p>Discover published source files and download selected files for local analysis.</p></div>
    <section className="card explorer-panel"><div className="explorer-tools">
      <button className="secondary" disabled={busy} onClick={() => void discover()}>Discover source files</button>
      <button className="secondary" disabled={busy || !selected.length} onClick={() => void download()}>Download selected</button>
    </div>
    {message && <p role="status">{message}</p>}
    {catalog && (Object.entries(catalog) as [keyof Catalog, SourceFile[]][]).map(([group, files]) => <div key={group}>
      <h2>{group.replaceAll("_", " ")}</h2>
      {files.length === 0 && <p>No files discovered.</p>}
      {files.map((f) => <label className="source-file" key={f.path}>
        <input type="checkbox" checked={selected.includes(f.path)} disabled={busy} onChange={(e) =>
          setSelected(e.target.checked ? [...selected, f.path] : selected.filter((p) => p !== f.path))} />
        <span>{f.path}{(f.size ?? f.bytes) != null ? ` · ${((f.size ?? f.bytes)! / 1048576).toFixed(1)} MB` : ""}</span>
      </label>)}
    </div>)}
    <ExplorerLink href="/snapshots">View local snapshots →</ExplorerLink></section>
  </main>;
}

export function MethodologyPage() {
  return <main className="explorer-page"><div className="explorer-heading"><p className="eyebrow">Reference</p>
    <h1>Methodology</h1><p>How historical exposure is calculated and where the data has limits.</p></div>
    <article className="card explorer-panel prose-panel">
      <h2>Exposure</h2><p>Gross exposure sums absolute source notionals. Net exposure applies the sign of each position size to its absolute notional. Long and short exposure are the positive and negative portions of net exposure.</p>
      <h2>Reference prices</h2><p>Estimated reference prices divide absolute source notional by absolute position size. These estimates are not verified exchange mark prices.</p>
      <h2>Equity and scenarios</h2><p>Historical equity remains unavailable until account collateral and position scope can be reconciled. Scenario inputs and calculated results are shown separately from historical observations.</p>
      <h2>Venue classification</h2><p>Market names with a colon use the prefix as the venue. Other markets are classified as Hyperliquid.</p>
      <ExplorerLink href="/data">Inspect source availability →</ExplorerLink>
    </article></main>;
}

export function SettingsPage() {
  const { light, collapsed, setTheme, setSidebar } = useExplorer();
  return <main className="explorer-page"><div className="explorer-heading"><p className="eyebrow">Workspace</p>
    <h1>Settings</h1><p>Preferences are saved in this browser.</p></div>
    <section className="card explorer-panel prose-panel"><h2>Appearance</h2>
      <label className="source-file"><input type="checkbox" checked={light} onChange={(e) => setTheme(e.target.checked)} /> Light theme</label>
      <label className="source-file"><input type="checkbox" checked={collapsed} onChange={(e) => setSidebar(e.target.checked)} /> Collapse sidebar</label>
      <h2>Keyboard shortcuts</h2><p>Use Ctrl or ⌘ K for the command palette. Press G followed by H, A, P, M, or S to open the overview, accounts, positions, markets, or snapshots.</p>
      <p>Press Escape to close the navigation drawer or command palette.</p>
    </section></main>;
}
