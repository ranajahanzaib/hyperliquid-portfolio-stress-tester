"use client";

import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useExplorer } from "./app-shell";
import { explorerPath, formatMoney, getJson, maskWallet, type ExplorerPage, type ExplorerRow } from "../lib/explorer";

type Resource = "accounts" | "positions" | "markets";
type Preset = { name: string; filters: Record<string, string> };
type Column = { key: keyof ExplorerRow; label: string; sortable?: boolean; money?: boolean };

const columns: Record<Resource, Column[]> = {
  accounts: [
    { key: "account", label: "Wallet", sortable: true }, { key: "position_count", label: "Positions", sortable: true },
    { key: "market_count", label: "Markets", sortable: true }, { key: "gross_exposure", label: "Gross", sortable: true, money: true },
    { key: "net_exposure", label: "Net", sortable: true, money: true },
  ],
  positions: [
    { key: "account", label: "Wallet", sortable: true }, { key: "market", label: "Market", sortable: true },
    { key: "venue", label: "Venue", sortable: true }, { key: "quantity", label: "Quantity", sortable: true },
    { key: "reference_price", label: "Est. price", sortable: true, money: true },
    { key: "gross_exposure", label: "Gross", sortable: true, money: true },
  ],
  markets: [
    { key: "market", label: "Market", sortable: true }, { key: "venue", label: "Venue", sortable: true },
    { key: "account_count", label: "Accounts", sortable: true }, { key: "position_count", label: "Positions", sortable: true },
    { key: "gross_exposure", label: "Gross", sortable: true, money: true },
    { key: "net_exposure", label: "Net", sortable: true, money: true },
  ],
};

function display(row: ExplorerRow, col: Column): string {
  const value = row[col.key];
  if (value === null) return "Unavailable";
  if (col.key === "account") return maskWallet(String(value));
  if (typeof value === "number") return col.money ? formatMoney(value) : value.toLocaleString("en-US", { maximumFractionDigits: 6 });
  return value;
}
function csvValue(value: unknown) {
  const text = String(value ?? "");
  const safe = typeof value === "string" && /^[\s]*[=+\-@]/.test(text) ? "'" + text : text;
  return '"' + safe.replaceAll('"', '""') + '"';
}

export function ExplorerTable({ resource, account, market }: { resource: Resource; account?: string; market?: string }) {
  const { snapshot, venue, update, href } = useExplorer();
  const url = useSearchParams();
  const sort = url.get("sort") ?? "gross_exposure";
  const direction = url.get("direction") === "asc" ? "asc" : "desc";
  const search = url.get("search") ?? "";
  const pageNumber = Math.max(0, Math.min(999999, Number(url.get("page")) || 0));
  const limit = resource === "positions" ? 200 : 50;
  const [response, setResponse] = useState<{ key: string; page?: ExplorerPage; error?: string } | null>(null);
  const [scroll, setScroll] = useState(0);
  const [drawer, setDrawer] = useState<ExplorerRow | null>(null);
  const [message, setMessage] = useState("");
  const [presets, setPresets] = useState<Preset[]>([]);
  const [presetName, setPresetName] = useState("");
  const [exporting, setExporting] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);
  const presetKey = `stresslab-filters-${resource}`;
  const filters = useMemo(() => {
    const p = new URLSearchParams({ limit: String(limit), offset: String(pageNumber * limit), sort, direction });
    if (search) p.set("search", search);
    if (venue) p.set("venue", venue);
    if (account) p.set("account", account);
    if (market) p.set("market", market);
    return p;
  }, [limit, pageNumber, sort, direction, search, venue, account, market]);
  const key = snapshot + resource + filters.toString();
  const page = response?.key === key ? response.page : undefined;
  const error = response?.key === key ? response.error : undefined;
  useEffect(() => {
    if (!snapshot) return;
    const controller = new AbortController();
    void getJson<ExplorerPage>(explorerPath(snapshot, resource, filters), controller.signal)
      .then((data) => setResponse({ key, page: data }))
      .catch((e: unknown) => {
        if (!controller.signal.aborted) setResponse({ key, error: e instanceof Error ? e.message : "Query failed." });
      });
    return () => controller.abort();
  }, [snapshot, resource, filters, key]);
  useEffect(() => {
    queueMicrotask(() => {
      try { setPresets(JSON.parse(localStorage.getItem(presetKey) ?? "[]") as Preset[]); } catch { setPresets([]); }
    });
  }, [presetKey]);
  useEffect(() => {
    if (!drawer) return;
    function close(event: KeyboardEvent) { if (event.key === "Escape") setDrawer(null); }
    window.addEventListener("keydown", close);
    return () => window.removeEventListener("keydown", close);
  }, [drawer]);
  function savePreset() {
    const name = presetName.trim();
    if (!name) return;
    const next = [...presets.filter((p) => p.name !== name), { name, filters: { sort, direction, search, venue } }];
    setPresets(next); localStorage.setItem(presetKey, JSON.stringify(next)); setPresetName(""); setMessage("Filter preset saved.");
  }
  function removePreset(name: string) {
    const next = presets.filter((p) => p.name !== name);
    setPresets(next); localStorage.setItem(presetKey, JSON.stringify(next));
  }
  async function copy(value: string) {
    try { await navigator.clipboard.writeText(value); setMessage("Wallet address copied."); }
    catch { setMessage("Clipboard unavailable in this browser."); }
  }
  async function exportCsv() {
    if (!snapshot) return;
    setExporting(true); setMessage("");
    try {
      const csvColumns = columns[resource];
      const lines = [csvColumns.map((c) => csvValue(c.label)).join(",")];
      let offset = 0;
      let total = 1;
      while (offset < total) {
        const p = new URLSearchParams(filters);
        p.set("limit", "500"); p.set("offset", String(offset));
        const part = await getJson<ExplorerPage>(explorerPath(snapshot, resource, p));
        total = part.total;
        if (!part.items.length) break;
        for (const row of part.items) lines.push(csvColumns.map((c) => csvValue(row[c.key])).join(","));
        offset += part.items.length;
      }
      const objectUrl = URL.createObjectURL(new Blob([lines.join("\r\n")], { type: "text/csv;charset=utf-8" }));
      const a = document.createElement("a"); a.href = objectUrl; a.download = `${resource}-${snapshot}.csv`; a.click();
      setTimeout(() => URL.revokeObjectURL(objectUrl), 1000);
      setMessage(`Exported ${offset.toLocaleString()} rows.`);
    } catch (e) { setMessage(e instanceof Error ? e.message : "Export failed."); }
    finally { setExporting(false); }
  }
  function submitSearch(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const value = String(new FormData(e.currentTarget).get("search") ?? "").trim();
    update({ search: value || null });
  }
  function changeSort(field: string) {
    update({ sort: field, direction: sort === field && direction === "desc" ? "asc" : "desc" });
  }
  function changePage(n: number) {
    setScroll(0);
    if (scrollRef.current) scrollRef.current.scrollTop = 0;
    update({ page: n ? String(n) : null }, false);
  }
  const rows = page?.items ?? [];
  const virtual = resource === "positions";
  const rowHeight = 44;
  const start = virtual ? Math.max(0, Math.min(rows.length, Math.floor(scroll / rowHeight) - 6)) : 0;
  const end = virtual ? Math.min(rows.length, start + 26) : rows.length;
  const cols = columns[resource];
  return <section className="card explorer-panel">
    <div className="explorer-tools">
      <form onSubmit={submitSearch} className="explorer-search">
        <label htmlFor={`${resource}-search`}>Search {resource}</label>
        <input key={search} id={`${resource}-search`} name="search" defaultValue={search} placeholder="Wallet, market or venue" />
        <button className="secondary">Search</button>
      </form>
      <button className="secondary" disabled={!page || exporting} onClick={() => void exportCsv()}>{exporting ? "Exporting…" : "Export CSV"}</button>
    </div>
    <details className="explorer-presets">
      <summary>Saved filter presets</summary>
      <div className="explorer-tools">
        <label>Preset name <input value={presetName} onChange={(e) => setPresetName(e.target.value)} /></label>
        <button className="secondary" disabled={!presetName.trim()} onClick={savePreset}>Save preset</button>
        {presets.map((p) => <span key={p.name}><button className="secondary" onClick={() => update({
          sort: p.filters.sort, direction: p.filters.direction, search: p.filters.search || null, venue: p.filters.venue || null,
        })}>{p.name}</button> <button aria-label={`Delete preset ${p.name}`} onClick={() => removePreset(p.name)}>×</button></span>)}
      </div>
    </details>
    {!snapshot ? <p>Select a snapshot or <Link href={href("/data")}>download source data</Link>.</p>
      : error ? <p role="alert">{error}</p> : !page ? <p role="status">Loading {resource}…</p> : <>
        <div className={`table-wrap explorer-scroll ${virtual ? "virtual-scroll" : ""}`} ref={scrollRef}
          onScroll={virtual ? (e) => setScroll(e.currentTarget.scrollTop) : undefined}>
          <table className="table explorer-table">
            <thead><tr>{cols.map((col) => <th key={col.key} scope="col"
              aria-sort={sort === col.key ? direction === "asc" ? "ascending" : "descending" : undefined}>
              {col.sortable ? <button onClick={() => changeSort(col.key)}>{col.label} {sort === col.key ? direction === "asc" ? "↑" : "↓" : ""}</button> : col.label}
            </th>)}<th>Details</th></tr></thead>
            <tbody>
              {start > 0 && <tr aria-hidden="true"><td colSpan={cols.length + 1} style={{ height: start * rowHeight, padding: 0, border: 0 }} /></tr>}
              {rows.slice(start, end).map((row, i) => <tr key={start + i}>
                {cols.map((col) => <td key={col.key}>
                  {col.key === "account" && row.account ? <button className="wallet-copy" title="Copy full wallet address"
                    onClick={() => void copy(row.account!)}>{display(row, col)}</button>
                    : col.key === "market" && row.market ? <Link href={href(`/markets/${encodeURIComponent(row.market)}`)}>{row.market}</Link>
                    : display(row, col)}
                </td>)}
                <td><button className="secondary" onClick={() => setDrawer(row)}>Inspect</button></td>
              </tr>)}
              {end < rows.length && <tr aria-hidden="true"><td colSpan={cols.length + 1} style={{ height: (rows.length - end) * rowHeight, padding: 0, border: 0 }} /></tr>}
            </tbody>
          </table>
          {!rows.length && <p>No matching rows.</p>}
        </div>
        <div className="explorer-pagination">
          <span>{page.total ? `${pageNumber * limit + 1}–${Math.min((pageNumber + 1) * limit, page.total)}` : "0"} of {page.total.toLocaleString()}</span>
          <button className="secondary" disabled={pageNumber === 0} onClick={() => changePage(pageNumber - 1)}>Previous</button>
          <button className="secondary" disabled={(pageNumber + 1) * limit >= page.total} onClick={() => changePage(pageNumber + 1)}>Next</button>
        </div>
      </>}
    {message && <p role="status">{message}</p>}
    {drawer && <div className="drawer-back" onMouseDown={(e) => { if (e.target === e.currentTarget) setDrawer(null); }}>
      <aside className="detail-drawer" role="dialog" aria-modal="true" aria-label="Row details">
        <div className="explorer-tools"><h2>Row details</h2><button className="secondary" onClick={() => setDrawer(null)}>Close</button></div>
        <dl>{Object.entries(drawer).filter(([, v]) => v !== null).map(([k, v]) => <div key={k}>
          <dt>{k.replaceAll("_", " ")}</dt><dd>{k === "account" ? maskWallet(String(v)) : String(v)}</dd>
        </div>)}</dl>
        {drawer.account && <><button className="secondary" onClick={() => void copy(drawer.account!)}>Copy wallet</button>{" "}
          <Link href={href(`/accounts/${encodeURIComponent(drawer.account)}`)}>Account page</Link></>}
        {drawer.market && <p><Link href={href(`/markets/${encodeURIComponent(drawer.market)}`)}>Market page</Link></p>}
      </aside>
    </div>}
  </section>;
}
