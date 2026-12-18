"use client";

import { useEffect, useState } from "react";
import Link from "next/link";

const api = process.env.NEXT_PUBLIC_STRESSLAB_API_URL ?? "http://127.0.0.1:8787";
const example = {
  portfolio_id: "",
  snapshot_id: "hypothetical",
  dataset_revision: "user-supplied positions",
  scenario_name: "",
  data_quality_warnings: [],
  simulation: {
    positions: [{ market: "BTC", size: 0.5, entry_price: 100, reference_price: 100 }],
    shocks: { BTC: -0.1 },
  },
};
type ReportItem = {
  id: number;
  simulated_at_ms: number;
  portfolio_id: string;
  snapshot_id: string;
  scenario_name: string;
};
const formats = ["html", "pdf", "csv", "json", "parquet", "svg"];
const exportUrl = (id: number, format: string) => `${api}/api/v1/reports/${id}/export/${format}`;

export default function Reports() {
  const [details, setDetails] = useState({
    portfolio_id: example.portfolio_id,
    snapshot_id: example.snapshot_id,
    dataset_revision: example.dataset_revision,
    scenario_name: example.scenario_name,
  });
  const [simulation, setSimulation] = useState(JSON.stringify(example.simulation, null, 2));
  const [warnings, setWarnings] = useState("");
  const [items, setItems] = useState<ReportItem[]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const saved = sessionStorage.getItem("stresslab-report-draft");
    if (saved) {
      try {
        const value = JSON.parse(saved);
        queueMicrotask(() => {
          setDetails((old) => ({ ...old, snapshot_id: value.snapshot_id, dataset_revision: value.dataset_revision }));
          setSimulation(JSON.stringify(value.simulation, null, 2));
        });
        sessionStorage.removeItem("stresslab-report-draft");
      } catch {
        queueMicrotask(() => setMessage("Could not read the scenario draft."));
      }
    }
    void fetch(`${api}/api/v1/reports`)
      .then(async (r) => {
        if (!r.ok) throw new Error(await r.text());
        return r.json() as Promise<ReportItem[]>;
      })
      .then(setItems)
      .catch(() => setMessage("Could not load report history. Check the local API."));
  }, []);

  async function save(e: React.FormEvent<HTMLFormElement>) {
    e.preventDefault();
    setMessage("");
    setBusy(true);
    try {
      const payload = {
        ...details,
        data_quality_warnings: warnings.split("\n").map((line) => line.trim()).filter(Boolean),
        simulation: JSON.parse(simulation),
      };
      const r = await fetch(`${api}/api/v1/reports`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(payload),
      });
      if (!r.ok) throw new Error(await r.text());
      const report = await r.json();
      setSelected(report.id);
      setItems((old) => [{
        id: report.id,
        simulated_at_ms: report.simulated_at_ms,
        portfolio_id: report.request.portfolio_id,
        snapshot_id: report.request.snapshot_id,
        scenario_name: report.request.scenario_name,
      }, ...old]);
      setMessage("Report saved.");
    } catch (err) {
      setMessage(err instanceof Error ? err.message : "Could not save report.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="report-page">
      <Link href="/">← Risk overview</Link>
      <h1>Reports</h1>
      <p>Create a saved simulation report or preview an existing report. Identifiers and prices are caller supplied.</p>
      <section className="card report-section">
        <h2>Create report</h2>
        <p>Review the identifiers, positions, and fractional shocks before saving.</p>
        <form onSubmit={(e) => void save(e)}>
          {([
            ["portfolio_id", "Portfolio ID"],
            ["snapshot_id", "Snapshot ID"],
            ["dataset_revision", "Dataset revision"],
            ["scenario_name", "Scenario name"],
          ] as const).map(([key, label]) => (
            <label className="report-field" key={key}>
              {label}
              <input required maxLength={200} value={details[key]}
                onChange={(e) => setDetails({ ...details, [key]: e.target.value })} />
            </label>
          ))}
          <label className="report-field" htmlFor="report-simulation">
            Simulation definition (JSON)
            <textarea id="report-simulation" value={simulation} onChange={(e) => setSimulation(e.target.value)} spellCheck={false} rows={14} />
          </label>
          <label className="report-field" htmlFor="report-warnings">
            Data-quality warnings (one per line)
            <textarea id="report-warnings" value={warnings} onChange={(e) => setWarnings(e.target.value)} rows={3} />
          </label>
          <button className="secondary" disabled={busy} type="submit">{busy ? "Saving…" : "Save report"}</button>
        </form>
        {message && <p role="status">{message}</p>}
      </section>
      <section className="card report-section">
        <h2>Report history</h2>
        {items.length ? (
          <ul className="report-list">
            {items.map((item) => (
              <li key={item.id}>
                <button className="secondary" onClick={() => setSelected(item.id)}>
                  #{item.id} · {item.scenario_name} · {item.portfolio_id}
                </button>
                <span> {new Date(item.simulated_at_ms).toISOString()} · {item.snapshot_id}</span>
              </li>
            ))}
          </ul>
        ) : <p>No saved reports.</p>}
      </section>
      {selected !== null && (
        <section className="card report-section">
          <h2>Preview #{selected}</h2>
          <div className="report-exports">
            {formats.map((format) => (
              <a key={format} href={exportUrl(selected, format)} target="_blank" rel="noreferrer">
                {format.toUpperCase()}
              </a>
            ))}
            <a href={exportUrl(selected, "html")} target="_blank" rel="noreferrer">Open / print</a>
          </div>
          <iframe title="Report preview" src={exportUrl(selected, "html")} />
        </section>
      )}
    </main>
  );
}
