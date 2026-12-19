"use client";

import Link from "next/link";
import { usePathname, useRouter, useSearchParams } from "next/navigation";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Activity, BarChart3, BookOpen, ChevronLeft, ChevronRight, Database, FlaskConical, Gauge,
  Layers3, Menu, Moon, Search, Settings2, Sun, WalletCards, X } from "lucide-react";
import { explorerPath, getJson, type ExplorerPage, type LocalSnapshot } from "../lib/explorer";

const links = [
  ["/", "Risk overview", Activity], ["/accounts", "Accounts", WalletCards],
  ["/positions", "Positions", Layers3], ["/markets", "Markets", BarChart3],
  ["/snapshots", "Snapshots", Database], ["/data", "Data", Database],
  ["/stress-test", "Scenario workspace", FlaskConical], ["/compare", "Compare scenarios", BarChart3],
  ["/leverage", "Leverage lab", Gauge], ["/reverse-stress", "Reverse stress", Activity],
  ["/reports", "Reports", BookOpen], ["/methodology", "Methodology", BookOpen],
  ["/settings", "Settings", Settings2],
] as const;

type ExplorerContextValue = {
  snapshot: string; venue: string; dates: string[]; venues: string[];
  registerDates: (dates: string[]) => void;
  refreshSnapshots: () => void; light: boolean; collapsed: boolean;
  setTheme: (light: boolean) => void; setSidebar: (collapsed: boolean) => void;
  update: (changes: Record<string, string | null>, resetPage?: boolean) => void;
  href: (path: string, extra?: Record<string, string>) => string;
};
const ExplorerContext = createContext<ExplorerContextValue | null>(null);
export function useExplorer() {
  const context = useContext(ExplorerContext);
  if (!context) throw new Error("Explorer shell is required.");
  return context;
}
export function ExplorerLink({ href, children, className }: { href: string; children: ReactNode; className?: string }) {
  const explorer = useExplorer();
  return <Link href={explorer.href(href)} className={className}>{children}</Link>;
}

export function AppShell({ children }: { children: ReactNode }) {
  const pathname = usePathname();
  const router = useRouter();
  const params = useSearchParams();
  const [local, setLocal] = useState<LocalSnapshot[]>([]);
  const [remote, setRemote] = useState<string[]>([]);
  const [venues, setVenues] = useState<string[]>([]);
  const [collapsed, setCollapsed] = useState(false);
  const [drawer, setDrawer] = useState(false);
  const [palette, setPalette] = useState(false);
  const [term, setTerm] = useState("");
  const [light, setLight] = useState(false);
  const [storedDate, setStoredDate] = useState("");
  const [storedVenue, setStoredVenue] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);
  const dates = useMemo(() => [...new Set([...local.map((s) => s.date), ...remote])].sort().reverse(), [local, remote]);
  const snapshot = params.get("snapshot") ?? (storedDate || dates[0] || "");
  const venue = params.get("venue") ?? storedVenue;
  const registerDates = useCallback((next: string[]) => setRemote(next), []);
  const refreshSnapshots = useCallback(() => {
    void getJson<LocalSnapshot[]>("/api/v1/explorer/snapshots").then(setLocal).catch(() => {});
  }, []);
  const setTheme = useCallback((value: boolean) => { setLight(value); localStorage.setItem("stresslab-theme", value ? "light" : "dark"); }, []);
  const setSidebar = useCallback((value: boolean) => { setCollapsed(value); localStorage.setItem("stresslab-sidebar", value ? "collapsed" : "expanded"); }, []);
  useEffect(() => {
    queueMicrotask(() => {
      setCollapsed(localStorage.getItem("stresslab-sidebar") === "collapsed");
      setLight(localStorage.getItem("stresslab-theme") === "light");
      setStoredDate(localStorage.getItem("stresslab-snapshot") ?? "");
      setStoredVenue(localStorage.getItem("stresslab-venue") ?? "");
    });
    refreshSnapshots();
  }, [refreshSnapshots]);
  useEffect(() => {
    document.documentElement.classList.toggle("light", light);
  }, [light]);
  useEffect(() => {
    if (!snapshot) return;
    const controller = new AbortController();
    void getJson<ExplorerPage>(explorerPath(snapshot, "positions", new URLSearchParams({ limit: "1" })), controller.signal)
      .then((p) => setVenues(p.venues)).catch(() => { if (!controller.signal.aborted) setVenues([]); });
    return () => controller.abort();
  }, [snapshot]);
  const update = useCallback((changes: Record<string, string | null>, resetPage = true) => {
    const next = new URLSearchParams(params.toString());
    if (resetPage) { next.delete("page"); next.delete("offset"); }
    for (const [key, value] of Object.entries(changes)) {
      if (value) next.set(key, value); else next.delete(key);
      if (key === "snapshot") { setStoredDate(value ?? ""); localStorage.setItem("stresslab-snapshot", value ?? ""); }
      if (key === "venue") { setStoredVenue(value ?? ""); localStorage.setItem("stresslab-venue", value ?? ""); }
    }
    router.replace(`${pathname}?${next.toString()}`, { scroll: false });
  }, [params, pathname, router]);
  const href = useCallback((path: string, extra: Record<string, string> = {}) => {
    const next = new URLSearchParams();
    if (snapshot) next.set("snapshot", snapshot);
    if (venue) next.set("venue", venue);
    for (const [k, v] of Object.entries(extra)) if (v) next.set(k, v);
    return next.size ? `${path}?${next}` : path;
  }, [snapshot, venue]);
  useEffect(() => {
    let prefix = 0;
    function keydown(event: KeyboardEvent) {
      const target = event.target as HTMLElement;
      const editing = ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName) || target.isContentEditable;
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault(); setPalette((v) => !v); setTerm(""); return;
      }
      if (event.key === "Escape") { setPalette(false); setDrawer(false); }
      if (editing || palette || event.metaKey || event.ctrlKey || event.altKey) return;
      if (event.key.toLowerCase() === "g") { prefix = Date.now(); return; }
      if (Date.now() - prefix < 1000) {
        const path = ({ h: "/", a: "/accounts", p: "/positions", m: "/markets", s: "/snapshots" } as Record<string, string>)[event.key.toLowerCase()];
        if (path) { event.preventDefault(); router.push(href(path)); }
        prefix = 0;
      }
    }
    window.addEventListener("keydown", keydown);
    return () => window.removeEventListener("keydown", keydown);
  }, [href, palette, router]);
  useEffect(() => { if (palette) searchRef.current?.focus(); }, [palette]);
  const current = links.find(([path]) => path === "/" ? pathname === "/" : pathname === path || pathname.startsWith(path + "/"));
  const context = { snapshot, venue, dates, venues, registerDates, refreshSnapshots, light, collapsed, setTheme, setSidebar, update, href };
  return <ExplorerContext.Provider value={context}>
    <div className={`app-shell ${collapsed ? "shell-collapsed" : ""}`}>
      {drawer && <button className="shell-scrim" aria-label="Close navigation" onClick={() => setDrawer(false)} />}
      <aside className={`sidebar shell-sidebar ${drawer ? "open" : ""}`}>
        <div className="brand"><span className="brandmark">S</span><span className="shell-label">stresslab</span></div>
        <button className="nav shell-toggle" onClick={() => {
          setSidebar(!collapsed);
        }} aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}>
          {collapsed ? <ChevronRight /> : <ChevronLeft />}<span className="shell-label">Collapse sidebar</span>
        </button>
        <nav aria-label="Main navigation">
          {links.map(([path, label, Icon], i) => <div key={path}>
            {[0, 6, 11].includes(i) && <div className="group shell-label">{i === 0 ? "Overview" : i === 6 ? "Analysis" : "Reference"}</div>}
            <Link href={href(path)} title={label} aria-label={label}
              className={`nav ${current?.[0] === path ? "active" : ""}`} onClick={() => setDrawer(false)}>
              <Icon aria-hidden="true" /><span className="shell-label">{label}</span>
            </Link>
          </div>)}
        </nav>
      </aside>
      <div className="shell-main">
        <header className="topbar shell-topbar">
          <div className="shell-crumb">
            <button className="iconbtn shell-menu" aria-label="Open navigation" onClick={() => setDrawer(true)}><Menu /></button>
            <Link href={href("/")}>StressLab</Link><span aria-hidden="true">/</span><b>{current?.[1] ?? "Workspace"}</b>
            {current && pathname.startsWith(current[0] + "/") && current[0] !== "/" && <><span aria-hidden="true">/</span><b>Detail</b></>}
          </div>
          <div className="top-actions shell-actions">
            <button className="iconbtn" aria-label="Open command palette" title="Command palette (Ctrl/⌘ K)" onClick={() => { setPalette(true); setTerm(""); }}><Search /></button>
            <select className="select" aria-label="Historical snapshot" value={snapshot} onChange={(e) => update({ snapshot: e.target.value, venue: null })}>
              <option value="">Select snapshot</option>
              {snapshot && !dates.includes(snapshot) && <option value={snapshot}>{snapshot}</option>}
              {dates.map((d) => <option key={d} value={d}>{d}</option>)}
            </select>
            <select className="select" aria-label="Venue" value={venue} onChange={(e) => update({ venue: e.target.value })}>
              <option value="">All venues</option>
              {venue && !venues.includes(venue) && <option value={venue}>{venue}</option>}
              {venues.map((v) => <option key={v} value={v}>{v}</option>)}
            </select>
            <button className="iconbtn" aria-label={`Switch to ${light ? "dark" : "light"} theme`} onClick={() => {
              setTheme(!light);
            }}>{light ? <Moon /> : <Sun />}</button>
          </div>
        </header>
        {children}
      </div>
      {palette && <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) setPalette(false); }}>
        <section className="command-palette card" role="dialog" aria-modal="true" aria-label="Command palette">
          <div className="command-head"><input ref={searchRef} placeholder="Search pages" value={term} onChange={(e) => setTerm(e.target.value)} />
            <button className="iconbtn" aria-label="Close command palette" onClick={() => setPalette(false)}><X /></button></div>
          <div className="command-list">{links.filter(([, label]) => label.toLowerCase().includes(term.toLowerCase())).map(([path, label, Icon]) =>
            <Link key={path} className="nav" href={href(path)} onClick={() => setPalette(false)}><Icon />{label}</Link>)}</div>
          <p className="workspace-note">Ctrl or ⌘ K opens this palette. Use G then H, A, P, M, or S to navigate.</p>
        </section>
      </div>}
    </div>
  </ExplorerContext.Provider>;
}
