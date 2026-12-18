use crate::{AppState, SimulationRequest, SimulationResult, simulate};
use axum::{
    Json,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    fmt::Write as _,
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

type ApiError = (StatusCode, String);

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ReportRequest {
    portfolio_id: String,
    snapshot_id: String,
    dataset_revision: String,
    scenario_name: String,
    #[serde(default)]
    data_quality_warnings: Vec<String>,
    simulation: SimulationRequest,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Report {
    id: i64,
    simulated_at_ms: u64,
    request: ReportRequest,
    result: SimulationResult,
    model_coverage: Vec<String>,
    methodology: Vec<String>,
}

#[derive(Serialize)]
pub struct ReportListItem {
    id: i64,
    simulated_at_ms: u64,
    portfolio_id: String,
    snapshot_id: String,
    scenario_name: String,
}

fn internal(error: impl ToString) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

fn invalid(message: impl Into<String>) -> ApiError {
    (StatusCode::UNPROCESSABLE_ENTITY, message.into())
}

fn db(path: &PathBuf) -> Result<Connection, ApiError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(internal)?;
    }
    let conn = Connection::open(path).map_err(internal)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(internal)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS reports (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            document TEXT NOT NULL
        );",
    )
    .map_err(internal)?;
    Ok(conn)
}

fn validate(req: &ReportRequest) -> Result<(), ApiError> {
    for (name, value) in [
        ("portfolio_id", &req.portfolio_id),
        ("snapshot_id", &req.snapshot_id),
        ("dataset_revision", &req.dataset_revision),
        ("scenario_name", &req.scenario_name),
    ] {
        if value.trim().is_empty() || value.len() > 200 {
            return Err(invalid(format!("{name} must contain 1 to 200 bytes.")));
        }
    }
    if req.data_quality_warnings.len() > 100
        || req.data_quality_warnings.iter().any(|s| s.len() > 1000)
    {
        return Err(invalid(
            "At most 100 warnings of 1,000 bytes each are allowed.",
        ));
    }
    Ok(())
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(request): Json<ReportRequest>,
) -> Result<(StatusCode, Json<Report>), ApiError> {
    validate(&request)?;
    let result = simulate(request.simulation.clone()).map_err(invalid)?;
    let mut report = Report {
        id: 0,
        simulated_at_ms: SystemTime::now().duration_since(UNIX_EPOCH).map_err(internal)?.as_millis() as u64,
        request,
        result,
        model_coverage: vec![
            "Deterministic instantaneous shocks on supplied positions only.".into(),
            "Portfolio and dataset identifiers are supplied by the caller; source provenance is not independently verified.".into(),
            "Liquidation distances compare against supplied thresholds only. Margin enforcement and execution are excluded.".into(),
        ],
        methodology: vec![
            "https://github.com/ranajahanzaib/hyperliquid-portfolio-stress-tester/blob/main/docs/stress-scenarios.md".into(),
            "https://github.com/ranajahanzaib/hyperliquid-portfolio-stress-tester/blob/main/docs/liquidation-proximity.md".into(),
        ],
    };
    let mut conn = db(&state.scenario_db_path)?;
    let tx = conn.transaction().map_err(internal)?;
    tx.execute("INSERT INTO reports(document) VALUES ('{}')", [])
        .map_err(internal)?;
    report.id = tx.last_insert_rowid();
    tx.execute(
        "UPDATE reports SET document=?1 WHERE id=?2",
        params![serde_json::to_string(&report).map_err(internal)?, report.id],
    )
    .map_err(internal)?;
    tx.commit().map_err(internal)?;
    Ok((StatusCode::CREATED, Json(report)))
}

fn load(conn: &Connection, id: i64) -> Result<Report, ApiError> {
    let doc: Option<String> = conn
        .query_row("SELECT document FROM reports WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .optional()
        .map_err(internal)?;
    serde_json::from_str(&doc.ok_or((StatusCode::NOT_FOUND, "Report not found.".into()))?)
        .map_err(internal)
}

pub async fn get(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<Report>, ApiError> {
    Ok(Json(load(&db(&state.scenario_db_path)?, id)?))
}

pub async fn list(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<ReportListItem>>, ApiError> {
    let conn = db(&state.scenario_db_path)?;
    let mut statement = conn
        .prepare("SELECT document FROM reports ORDER BY id DESC")
        .map_err(internal)?;
    let rows = statement
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(internal)?;
    let mut items = Vec::new();
    for row in rows {
        let report: Report = serde_json::from_str(&row.map_err(internal)?).map_err(internal)?;
        items.push(ReportListItem {
            id: report.id,
            simulated_at_ms: report.simulated_at_ms,
            portfolio_id: report.request.portfolio_id,
            snapshot_id: report.request.snapshot_id,
            scenario_name: report.request.scenario_name,
        });
    }
    Ok(Json(items))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn number(n: Option<f64>) -> String {
    n.map(|v| format!("{v:.2}"))
        .unwrap_or_else(|| "Unavailable".into())
}

fn crossed(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "Crossed",
        Some(false) => "Not crossed",
        None => "Unavailable",
    }
}

fn chart(report: &Report) -> String {
    let entries = &report.result.market_pnl;
    let max = entries.values().map(|v| v.abs()).fold(1.0_f64, f64::max);
    let height = 48 + entries.len() * 28;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" role="img" aria-label="Incremental P&amp;L by market" viewBox="0 0 720 {height}"><rect width="720" height="{height}" fill="white"/><text x="12" y="19" font-family="Arial" font-size="14" fill="#17212b">Incremental P&amp;L by market</text><path d="M 360 30 V {height}" stroke="#8894a0"/>"##
    );
    for (i, (market, value)) in entries.iter().enumerate() {
        let y = 35 + i * 28;
        let width = value.abs() / max * 210.0;
        let x = if *value < 0.0 { 360.0 - width } else { 360.0 };
        let color = if *value < 0.0 { "#c44759" } else { "#168361" };
        let _ = write!(
            svg,
            r#"<text x="12" y="{}" font-family="Arial" font-size="12">{}</text><rect x="{x:.2}" y="{y}" width="{width:.2}" height="16" fill="{color}"/><text x="590" y="{}" font-family="Arial" font-size="12">{value:.2}</text>"#,
            y + 13,
            escape(market),
            y + 13
        );
    }
    svg.push_str("</svg>");
    svg
}

fn html(report: &Report) -> String {
    let r = &report.request;
    let s = &report.result;
    let mut out = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>StressLab report {}</title><style>
body{{font:15px/1.5 Arial,sans-serif;color:#17212b;max-width:1050px;margin:32px auto;padding:0 20px}}h1,h2{{line-height:1.2}}table{{border-collapse:collapse;width:100%;font-size:13px}}th,td{{border-bottom:1px solid #ccd4dc;padding:7px;text-align:left}}svg{{width:100%;max-height:650px}}pre{{white-space:pre-wrap;overflow-wrap:anywhere}}@media print{{body{{margin:0;max-width:none}}thead{{display:table-header-group}}tr,svg{{break-inside:avoid}}h2{{break-after:avoid}}}}
</style></head><body><h1>StressLab report #{}</h1><p>Portfolio {} · Snapshot {} · Dataset revision {}</p><p>Scenario {} · Simulation timestamp {} ms UTC</p>
<h2>Before and after</h2><table><thead><tr><th>Metric</th><th>Before</th><th>After</th></tr></thead><tbody>
<tr><td>Gross exposure</td><td>{:.2}</td><td>{:.2}</td></tr>
<tr><td>Net exposure</td><td>{:.2}</td><td>{:.2}</td></tr>
<tr><td>Equity</td><td>{}</td><td>{}</td></tr>
</tbody></table><p>Incremental P&amp;L: {:.2}</p><p>Equity scope: {}</p>
<h2>Scenario definition</h2><pre>{}</pre><h2>Market attribution</h2>"#,
        report.id,
        report.id,
        escape(&r.portfolio_id),
        escape(&r.snapshot_id),
        escape(&r.dataset_revision),
        escape(&r.scenario_name),
        report.simulated_at_ms,
        s.baseline_gross,
        s.stressed_gross,
        s.net_exposure,
        s.net_exposure + s.pnl_change,
        number(s.baseline_equity),
        number(s.stressed_equity),
        s.pnl_change,
        escape(&s.equity_scope),
        escape(&serde_json::to_string_pretty(&r.simulation).unwrap_or_default())
    );
    out.push_str(&chart(report));
    out.push_str(
        "<table><thead><tr><th>Market</th><th>Incremental P&amp;L</th></tr></thead><tbody>",
    );
    for (market, pnl) in &s.market_pnl {
        let _ = write!(out, "<tr><td>{}</td><td>{pnl:.2}</td></tr>", escape(market));
    }
    out.push_str("</tbody></table><h2>Position results</h2><table><thead><tr><th>Market</th><th>Quantity</th><th>Baseline price</th><th>Stressed price</th><th>P&amp;L</th><th>Threshold distance % before / after</th><th>Threshold status before / after</th></tr></thead><tbody>");
    for p in &s.positions {
        let _ = write!(
            out,
            "<tr><td>{}</td><td>{:.6}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{} / {}</td><td>{} / {}</td></tr>",
            escape(&p.market),
            p.quantity,
            p.baseline_price,
            p.stressed_price,
            p.pnl_change,
            number(p.liquidation_distance_pct),
            number(p.stressed_liquidation_distance_pct),
            crossed(p.threshold_crossed_baseline),
            crossed(p.threshold_crossed_stressed)
        );
    }
    out.push_str("</tbody></table><h2>Assumptions and model coverage</h2><ul>");
    for item in s
        .assumptions
        .iter()
        .chain(&report.model_coverage)
        .chain(&r.data_quality_warnings)
    {
        let _ = write!(out, "<li>{}</li>", escape(item));
    }
    let _ = write!(
        out,
        "</ul><p>Liquidation model: {}</p><h2>Methodology</h2><ul>",
        escape(&s.liquidation_mode)
    );
    for url in &report.methodology {
        let _ = write!(
            out,
            r#"<li><a href="{}">{}</a></li>"#,
            escape(url),
            escape(url)
        );
    }
    out.push_str("</ul></body></html>");
    out
}

fn csv_text(s: &str) -> String {
    // Prevent spreadsheet formulas in caller-provided fields.
    let safe = if s.trim_start().starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_owned()
    };
    format!("\"{}\"", safe.replace('"', "\"\""))
}

fn csv(report: &Report) -> String {
    let r = &report.request;
    let mut out = String::from(
        "report_id,portfolio_id,snapshot_id,dataset_revision,scenario_name,simulated_at_ms,market,quantity,baseline_price,stressed_price,shock,baseline_notional,stressed_notional,pnl_change,threshold_distance_pct,stressed_threshold_distance_pct,report_metadata_json\n",
    );
    let metadata = csv_text(&serde_json::to_string(report).unwrap_or_default());
    for (index, p) in report.result.positions.iter().enumerate() {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            report.id,
            csv_text(&r.portfolio_id),
            csv_text(&r.snapshot_id),
            csv_text(&r.dataset_revision),
            csv_text(&r.scenario_name),
            report.simulated_at_ms,
            csv_text(&p.market),
            p.quantity,
            p.baseline_price,
            p.stressed_price,
            p.shock,
            p.baseline_notional,
            p.stressed_notional,
            p.pnl_change,
            p.liquidation_distance_pct
                .map(|v| v.to_string())
                .unwrap_or_default(),
            p.stressed_liquidation_distance_pct
                .map(|v| v.to_string())
                .unwrap_or_default(),
            if index == 0 {
                metadata.as_str()
            } else {
                "\"\""
            }
        );
    }
    out
}

fn parquet(report: &Report) -> Result<Vec<u8>, ApiError> {
    let dir = tempfile::tempdir().map_err(internal)?;
    let path = dir.path().join("report.parquet");
    let conn = duckdb::Connection::open_in_memory().map_err(internal)?;
    conn.execute_batch("CREATE TABLE positions(report_id BIGINT, portfolio_id VARCHAR, snapshot_id VARCHAR, dataset_revision VARCHAR, scenario_name VARCHAR, simulated_at_ms UBIGINT, market VARCHAR, quantity DOUBLE, baseline_price DOUBLE, stressed_price DOUBLE, shock DOUBLE, baseline_notional DOUBLE, stressed_notional DOUBLE, pnl_change DOUBLE, threshold_distance_pct DOUBLE, stressed_threshold_distance_pct DOUBLE, report_metadata_json VARCHAR)").map_err(internal)?;
    let metadata = serde_json::to_string(report).map_err(internal)?;
    let r = &report.request;
    {
        let mut stmt = conn
            .prepare(
                "INSERT INTO positions VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .map_err(internal)?;
        for (index, p) in report.result.positions.iter().enumerate() {
            stmt.execute(duckdb::params![
                report.id,
                r.portfolio_id,
                r.snapshot_id,
                r.dataset_revision,
                r.scenario_name,
                report.simulated_at_ms,
                p.market,
                p.quantity,
                p.baseline_price,
                p.stressed_price,
                p.shock,
                p.baseline_notional,
                p.stressed_notional,
                p.pnl_change,
                p.liquidation_distance_pct,
                p.stressed_liquidation_distance_pct,
                if index == 0 {
                    Some(metadata.as_str())
                } else {
                    None
                }
            ])
            .map_err(internal)?;
        }
    }
    let path_sql = path.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("COPY positions TO '{path_sql}' (FORMAT PARQUET)"))
        .map_err(internal)?;
    std::fs::read(path).map_err(internal)
}

fn pdf_ascii(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            '\n' | '\r' | '\t' => ' ',
            '−' | '–' | '—' => '-',
            '·' => ' ',
            ' '..='~' => c,
            _ => '?',
        })
        .collect()
}

fn pdf_literal(value: &str) -> String {
    pdf_ascii(value)
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}

fn pdf_text(stream: &mut String, x: f64, y: f64, size: f64, value: &str) {
    let _ = writeln!(
        stream,
        "BT /F1 {size} Tf {x} {y} Td ({}) Tj ET",
        pdf_literal(value)
    );
}

fn pdf(report: &Report) -> Vec<u8> {
    let r = &report.request;
    let s = &report.result;
    let mut lines = Vec::new();
    lines.push(format!("StressLab report #{}", report.id));
    lines.push(format!(
        "Portfolio: {} | Snapshot: {}",
        r.portfolio_id, r.snapshot_id
    ));
    lines.push(format!("Dataset revision: {}", r.dataset_revision));
    lines.push(format!(
        "Scenario: {} | Timestamp: {} ms UTC",
        r.scenario_name, report.simulated_at_ms
    ));
    lines.push(format!(
        "Gross exposure: {:.2} before / {:.2} after",
        s.baseline_gross, s.stressed_gross
    ));
    lines.push(format!(
        "Net exposure: {:.2} before / {:.2} after",
        s.net_exposure,
        s.net_exposure + s.pnl_change
    ));
    lines.push(format!(
        "Equity: {} before / {} after",
        number(s.baseline_equity),
        number(s.stressed_equity)
    ));
    lines.push(format!(
        "Incremental P&L: {:.2} | Equity scope: {}",
        s.pnl_change, s.equity_scope
    ));
    lines.push("Scenario shocks (fractional price changes):".into());
    for (market, shock) in &r.simulation.shocks {
        lines.push(format!("  {market}: {shock}"));
    }
    lines.push("Position results (hypothetical):".into());
    for (p, input) in s.positions.iter().zip(&r.simulation.positions) {
        lines.push(format!(
            "{} qty {:.6} | price {:.2} -> {:.2} | P&L {:.2}",
            p.market, p.quantity, p.baseline_price, p.stressed_price, p.pnl_change
        ));
        lines.push(format!(
            "  Entry: {:.2} | Supplied threshold: {} | Distance %: {} -> {}",
            input.entry_price,
            number(input.liquidation_price),
            number(p.liquidation_distance_pct),
            number(p.stressed_liquidation_distance_pct)
        ));
        lines.push(format!(
            "  Threshold status: {} -> {}",
            crossed(p.threshold_crossed_baseline),
            crossed(p.threshold_crossed_stressed)
        ));
    }
    lines.push(format!("Liquidation model: {}", s.liquidation_mode));
    lines.push("Assumptions, model coverage and data-quality warnings:".into());
    lines.extend(
        s.assumptions
            .iter()
            .chain(&report.model_coverage)
            .chain(&r.data_quality_warnings)
            .cloned(),
    );
    lines.push("Methodology:".into());
    lines.extend(report.methodology.iter().cloned());

    // Wrap before PDF escaping so each line fits the page.
    let mut wrapped = Vec::new();
    for line in lines {
        let ascii = pdf_ascii(&line);
        let mut current = String::new();
        for word in ascii.split_whitespace() {
            if !current.is_empty() && current.len() + 1 + word.len() > 90 {
                wrapped.push(std::mem::take(&mut current));
            }
            let mut parts = word.as_bytes().chunks(90).peekable();
            while let Some(part) = parts.next() {
                let part = std::str::from_utf8(part).expect("PDF text is ASCII");
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(part);
                if parts.peek().is_some() {
                    wrapped.push(std::mem::take(&mut current));
                }
            }
        }
        if !current.is_empty() {
            wrapped.push(current);
        }
    }
    let mut streams = Vec::new();
    for page in wrapped.chunks(48) {
        let mut stream = String::new();
        for (i, line) in page.iter().enumerate() {
            pdf_text(&mut stream, 40.0, 752.0 - i as f64 * 14.0, 10.0, line);
        }
        streams.push(stream);
    }
    let markets: Vec<_> = s.market_pnl.iter().collect();
    let max = markets.iter().map(|(_, v)| v.abs()).fold(1.0_f64, f64::max);
    for page in markets.chunks(18) {
        let mut stream = String::new();
        pdf_text(&mut stream, 40.0, 752.0, 15.0, "Incremental P&L by market");
        for (i, (market, value)) in page.iter().enumerate() {
            let y = 710.0 - i as f64 * 36.0;
            let width = value.abs() / max * 125.0;
            let x = if **value < 0.0 { 330.0 - width } else { 330.0 };
            let color = if **value < 0.0 {
                "0.77 0.28 0.35"
            } else {
                "0.09 0.51 0.38"
            };
            let _ = writeln!(
                stream,
                "0.55 0.6 0.65 RG 330 {} m 330 {} l S {color} rg {x:.2} {y} {width:.2} 12 re f 0 0 0 rg",
                y - 3.0,
                y + 16.0
            );
            pdf_text(
                &mut stream,
                40.0,
                y,
                10.0,
                &market.chars().take(20).collect::<String>(),
            );
            pdf_text(&mut stream, 465.0, y, 9.0, &format!("{value:.2}"));
        }
        streams.push(stream);
    }
    // PDF 1.4 with a shared standard font and one content stream per page.
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Count {} /Kids [{}] >>",
            streams.len(),
            (0..streams.len())
                .map(|i| format!("{} 0 R", 4 + i * 2))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    for (i, stream) in streams.into_iter().enumerate() {
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", 5 + i * 2));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.len(),
            stream
        ));
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![0];
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for offset in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    out
}

pub async fn export(
    State(state): State<Arc<AppState>>,
    Path((id, format)): Path<(i64, String)>,
) -> Result<Response, ApiError> {
    let report = load(&db(&state.scenario_db_path)?, id)?;
    let (mime, bytes) = match format.as_str() {
        "json" => (
            "application/json",
            serde_json::to_vec_pretty(&report).map_err(internal)?,
        ),
        "csv" => ("text/csv; charset=utf-8", csv(&report).into_bytes()),
        "html" => ("text/html; charset=utf-8", html(&report).into_bytes()),
        "pdf" => ("application/pdf", pdf(&report)),
        "svg" => ("image/svg+xml", chart(&report).into_bytes()),
        "parquet" => ("application/vnd.apache.parquet", parquet(&report)?),
        _ => return Err((StatusCode::NOT_FOUND, "Unknown report format.".into())),
    };
    let disposition = if format == "html" || format == "svg" {
        "inline"
    } else {
        "attachment"
    };
    Ok((
        [
            (header::CONTENT_TYPE, mime.to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("{disposition}; filename=\"stresslab-report-{id}.{format}\""),
            ),
        ],
        bytes,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Report {
        let request: ReportRequest = serde_json::from_value(serde_json::json!({
            "portfolio_id": "<portfolio>",
            "snapshot_id": "2025-12-15",
            "dataset_revision": "revision",
            "scenario_name": "=shock",
            "data_quality_warnings": ["Missing collateral"],
            "simulation": {
                "positions": [
                    {"market":"BTC","size":1.0,"entry_price":100.0,"reference_price":100.0,"liquidation_price":80.0},
                    {"market":"ETH","size":-2.0,"entry_price":50.0,"reference_price":50.0}
                ],
                "shocks": {"BTC":-0.1,"ETH":0.2}
            }
        })).unwrap();
        let result = simulate(request.simulation.clone()).unwrap();
        Report {
            id: 1,
            simulated_at_ms: 1,
            request,
            result,
            model_coverage: vec!["Supplied positions only".into()],
            methodology: vec!["https://example.com/method".into()],
        }
    }

    #[test]
    fn exports_preserve_results_and_escape_user_content() {
        let report = sample();
        let page = html(&report);
        assert!(page.contains("&lt;portfolio&gt;"));
        assert!(!page.contains("<portfolio>"));
        assert!(page.contains("Missing collateral"));
        assert!(page.contains("Net exposure"));
        assert!(chart(&report).contains("BTC"));
        let data = csv(&report);
        assert!(data.contains("\"'=shock\""));
        assert!(data.contains("threshold_distance_pct"));
        let document = pdf(&report);
        assert!(document.starts_with(b"%PDF-1.4"));
        assert!(document.ends_with(b"%%EOF\n"));
        let parquet_data = parquet(&report).unwrap();
        assert!(parquet_data.starts_with(b"PAR1"));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.parquet");
        std::fs::write(&path, parquet_data).unwrap();
        let conn = duckdb::Connection::open_in_memory().unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM read_parquet(?)",
                duckdb::params![path.to_string_lossy().as_ref()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn saved_reports_round_trip_and_validate() {
        let mut report = sample();
        assert!(validate(&report.request).is_ok());
        report.request.portfolio_id.clear();
        assert!(validate(&report.request).is_err());
        let dir = tempfile::tempdir().unwrap();
        let conn = db(&dir.path().join("reports.sqlite")).unwrap();
        conn.execute(
            "INSERT INTO reports(id, document) VALUES (?1, ?2)",
            params![report.id, serde_json::to_string(&report).unwrap()],
        )
        .unwrap();
        let restored = load(&conn, report.id).unwrap();
        assert_eq!(restored.result.pnl_change, -30.0);
        assert_eq!(load(&conn, 999).unwrap_err().0, StatusCode::NOT_FOUND);
    }
}
