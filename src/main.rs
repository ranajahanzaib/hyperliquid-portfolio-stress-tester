mod analytics;
mod explorer;
mod liquidation;
mod pricing;
mod reports;
mod scenarios;
mod stress_lab;
mod workspace;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderValue, Method, StatusCode, header},
    routing::{get, patch, post},
};
use duckdb::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::Arc,
};
use tokio::io::AsyncWriteExt;
use tower_http::{cors::CorsLayer, trace::TraceLayer};

#[derive(Clone)]
struct AppState {
    client: reqwest::Client,
    scenario_db_path: PathBuf,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Position {
    pub market: String,
    pub size: f64,
    pub entry_price: f64,
    pub reference_price: f64,
    #[serde(default)]
    pub liquidation_price: Option<f64>,
    #[serde(default)]
    pub venue: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SimulationRequest {
    pub positions: Vec<Position>,
    pub shocks: BTreeMap<String, f64>,
    #[serde(default)]
    pub account_equity: Option<f64>,
    #[serde(default)]
    pub collateral_scope_verified: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SimulationResult {
    pub baseline_gross: f64,
    pub stressed_gross: f64,
    pub net_exposure: f64,
    pub pnl_change: f64,
    pub pnl_change_pct_equity: Option<f64>,
    pub baseline_equity: Option<f64>,
    pub stressed_equity: Option<f64>,
    pub positions: Vec<PositionResult>,
    pub market_pnl: BTreeMap<String, f64>,
    pub assumptions: Vec<String>,
    pub equity_scope: String,
    pub liquidation_mode: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PositionResult {
    pub market: String,
    pub quantity: f64,
    pub baseline_price: f64,
    pub stressed_price: f64,
    pub shock: f64,
    pub baseline_notional: f64,
    pub stressed_notional: f64,
    pub pnl_change: f64,
    pub baseline_unrealized_pnl: f64,
    pub stressed_unrealized_pnl: f64,
    pub liquidation_distance_pct: Option<f64>,
    pub stressed_liquidation_distance_pct: Option<f64>,
    pub threshold_crossed_baseline: Option<bool>,
    pub threshold_crossed_stressed: Option<bool>,
}

fn simulate(req: SimulationRequest) -> Result<SimulationResult, String> {
    if req.positions.is_empty() {
        return Err("Add at least one position.".into());
    }
    if req.positions.len() > 5000 {
        return Err("Simulation is limited to 5,000 positions.".into());
    }
    if req
        .account_equity
        .is_some_and(|e| !e.is_finite() || e <= 0.0)
    {
        return Err("Account equity must be positive and finite.".into());
    }
    if req
        .shocks
        .iter()
        .any(|(m, s)| m.is_empty() || !s.is_finite() || *s <= -1.0 || *s > 10.0)
    {
        return Err(
            "Shocks must be finite, greater than -100%, and no greater than +1,000%.".into(),
        );
    }
    let (mut base_gross, mut stress_gross, mut net, mut pnl) = (0.0, 0.0, 0.0, 0.0);
    let mut rows = Vec::with_capacity(req.positions.len());
    let mut market_pnl = BTreeMap::new();
    for p in req.positions {
        if p.market.trim().is_empty()
            || [p.size, p.entry_price, p.reference_price]
                .iter()
                .any(|v| !v.is_finite())
            || p.entry_price <= 0.0
            || p.reference_price <= 0.0
        {
            return Err(format!("Invalid position values for {}.", p.market));
        }
        if p.liquidation_price
            .is_some_and(|v| !v.is_finite() || v <= 0.0)
        {
            return Err(format!(
                "Invalid reported liquidation price for {}.",
                p.market
            ));
        }
        let shock = *req.shocks.get(&p.market).unwrap_or(&0.0);
        let stressed = p.reference_price * (1.0 + shock);
        let base_notional = p.size.abs() * p.reference_price;
        let stress_notional = p.size.abs() * stressed;
        let contribution = p.size * (stressed - p.reference_price);
        let base_upnl = p.size * (p.reference_price - p.entry_price);
        let stress_upnl = p.size * (stressed - p.entry_price);
        if [
            stressed,
            base_notional,
            stress_notional,
            contribution,
            base_upnl,
            stress_upnl,
        ]
        .iter()
        .any(|v| !v.is_finite())
        {
            return Err(format!("Position calculations overflow for {}.", p.market));
        }
        base_gross += base_notional;
        stress_gross += stress_notional;
        net += p.size * p.reference_price;
        pnl += contribution;
        *market_pnl.entry(p.market.clone()).or_insert(0.0) += contribution;
        let liq = p.liquidation_price;
        let liquidation_distance_pct = liq
            .and_then(|l| liquidation::directional_distance(p.size, p.reference_price, l))
            .map(|d| d * 100.0);
        let stressed_liquidation_distance_pct = liq
            .and_then(|l| liquidation::directional_distance(p.size, stressed, l))
            .map(|d| d * 100.0);
        let threshold_crossed_baseline =
            liq.and_then(|l| liquidation::threshold_crossed(p.size, p.reference_price, l));
        let threshold_crossed_stressed =
            liq.and_then(|l| liquidation::threshold_crossed(p.size, stressed, l));
        rows.push(PositionResult {
            market: p.market,
            quantity: p.size,
            baseline_price: p.reference_price,
            stressed_price: stressed,
            shock,
            baseline_notional: base_notional,
            stressed_notional: stress_notional,
            pnl_change: contribution,
            baseline_unrealized_pnl: base_upnl,
            stressed_unrealized_pnl: stress_upnl,
            liquidation_distance_pct,
            stressed_liquidation_distance_pct,
            threshold_crossed_baseline,
            threshold_crossed_stressed,
        });
    }
    if [base_gross, stress_gross, net, pnl]
        .iter()
        .chain(market_pnl.values())
        .any(|v| !v.is_finite())
    {
        return Err("Portfolio calculations overflow.".into());
    }
    let equity_valid = req.collateral_scope_verified && req.account_equity.is_some();
    let equity = if equity_valid {
        req.account_equity
    } else {
        None
    };
    if equity.is_some_and(|e| !(e + pnl).is_finite() || !(pnl / e * 100.0).is_finite()) {
        return Err("Equity calculations overflow.".into());
    }
    Ok(SimulationResult {
        baseline_gross: base_gross,
        stressed_gross: stress_gross,
        net_exposure: net,
        pnl_change: pnl,
        pnl_change_pct_equity: equity.map(|e| pnl / e * 100.0),
        baseline_equity: equity,
        stressed_equity: equity.map(|e| e + pnl),
        positions: rows,
        market_pnl,
        assumptions: [
            "Positions remain constant; no trades or voluntary closes.",
            "No funding, fees, slippage, market impact, or liquidation execution.",
            "Account equity is reported only when collateral scope is verified.",
            "Liquidation fields are a snapshot liquidation-threshold comparison against the reported price, not a margin-aware estimate or a realized liquidation.",
        ].into_iter().map(str::to_owned).collect(),
        equity_scope: if equity_valid {
            "verified"
        } else {
            "unavailable: position and account collateral scope not verified"
        }.into(),
        liquidation_mode: liquidation::MODE_A_LABEL.into(),
    })
}

#[derive(Deserialize)]
struct HubFile {
    path: String,
    size: Option<u64>,
    #[serde(default)]
    lfs: Option<HubLfs>,
}
#[derive(Deserialize)]
struct HubLfs {
    oid: Option<String>,
}
#[derive(Serialize)]
struct SourceFile {
    path: String,
    bytes: u64,
    sha256: Option<String>,
}
#[derive(Serialize)]
struct Discovery {
    repository: String,
    revision: String,
    positions: Vec<SourceFile>,
    account_values: Vec<SourceFile>,
    candles_1m: Vec<SourceFile>,
    source_url: String,
    note: &'static str,
}

fn scan_local_parquets(dir: &str, prefix: &str, file_prefix: &str) -> Vec<SourceFile> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            if name.starts_with(file_prefix) && name.ends_with(".parquet") {
                let bytes = e.metadata().ok()?.len();
                Some(SourceFile {
                    path: format!("{prefix}/{name}"),
                    bytes,
                    sha256: None,
                })
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

fn discover_local_fallback() -> Option<Discovery> {
    let positions = scan_local_parquets("data/raw/snapshots", "snapshots", "positions_");
    let account_values = scan_local_parquets("data/raw/snapshots", "snapshots", "account_values_");
    let candles_1m = scan_local_parquets("data/raw/candles_1m", "candles_1m", "candles_1m_");
    if positions.is_empty() && account_values.is_empty() && candles_1m.is_empty() {
        return None;
    }
    Some(Discovery {
        repository: "Hydromancer/hyperliquid-reservoir".into(),
        revision: "local cache (remote discovery unavailable)".into(),
        positions,
        account_values,
        candles_1m,
        source_url: "https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir".into(),
        note: "Remote Hugging Face discovery was unavailable; showing locally cached Parquet files under data/raw/.",
    })
}

async fn discover(State(s): State<Arc<AppState>>) -> Result<Json<Discovery>, (StatusCode, String)> {
    let snapshots = match fetch_tree(
        &s.client,
        "https://huggingface.co/api/datasets/Hydromancer/hyperliquid-reservoir/tree/main/snapshots?recursive=true&expand=true&limit=50",
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if let Some(local) = discover_local_fallback() {
                return Ok(Json(local));
            }
            return Err((StatusCode::BAD_GATEWAY, e));
        }
    };
    let candles = match fetch_tree(
        &s.client,
        "https://huggingface.co/api/datasets/Hydromancer/hyperliquid-reservoir/tree/main/candles_1m?recursive=true&expand=true&limit=50",
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if let Some(local) = discover_local_fallback() {
                return Ok(Json(local));
            }
            return Err((StatusCode::BAD_GATEWAY, e));
        }
    };
    let collect = |prefix: &str| {
        snapshots
            .iter()
            .filter(|f| f.path.starts_with(prefix) && f.path.ends_with(".parquet"))
            .map(|f| SourceFile {
                path: f.path.clone(),
                bytes: f.size.unwrap_or(0),
                sha256: f.lfs.as_ref().and_then(|l| l.oid.clone()),
            })
            .collect()
    };
    let candle_files = candles
        .iter()
        .filter(|f| f.path.starts_with("candles_1m/") && f.path.ends_with(".parquet"))
        .map(|f| SourceFile {
            path: f.path.clone(),
            bytes: f.size.unwrap_or(0),
            sha256: f.lfs.as_ref().and_then(|l| l.oid.clone()),
        })
        .collect();
    Ok(Json(Discovery {
        repository: "Hydromancer/hyperliquid-reservoir".into(),
        revision: "main (discovered at request time)".into(),
        positions: collect("snapshots/positions_"),
        account_values: collect("snapshots/account_values_"),
        candles_1m: candle_files,
        source_url: "https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir".into(),
        note: "Repository files are discovered live. No data is downloaded by discovery.",
    }))
}

async fn fetch_tree(client: &reqwest::Client, first_url: &str) -> Result<Vec<HubFile>, String> {
    let mut next = Some(first_url.to_string());
    let mut all = Vec::new();
    let mut pages = 0;
    while let Some(url) = next.take() {
        pages += 1;
        if pages > 100 {
            return Err("Dataset listing exceeded the 100-page safety limit.".into());
        }
        let response = client
            .get(&url)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?;
        let link = response
            .headers()
            .get(reqwest::header::LINK)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        next = link
            .split(',')
            .find(|part| part.contains("rel=\"next\""))
            .and_then(|part| part.split_once('<')?.1.split_once('>'))
            .map(|(url, _)| url.to_string());
        let mut page = response
            .json::<Vec<HubFile>>()
            .await
            .map_err(|e| e.to_string())?;
        all.append(&mut page);
    }
    Ok(all)
}
async fn simulate_handler(
    Json(req): Json<SimulationRequest>,
) -> Result<Json<SimulationResult>, (StatusCode, String)> {
    simulate(req)
        .map(Json)
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e))
}

async fn resolve_price_handler(
    Json(req): Json<pricing::PriceResolutionRequest>,
) -> Result<Json<pricing::PriceResolution>, (StatusCode, String)> {
    if req.candles.len() > 100_000 {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "Price resolution accepts at most 100,000 candles.".into(),
        ));
    }
    if req.snapshot_timestamp_ms < 0 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Snapshot timestamp must be a non-negative Unix millisecond value.".into(),
        ));
    }
    Ok(Json(pricing::resolve_reference_price(req)))
}

#[derive(Debug, Deserialize)]
struct PageQuery {
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    offset: Option<u64>,
    #[serde(default)]
    account: Option<String>,
    venue: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct VenueQuery {
    venue: Option<String>,
}

fn venue_filter(value: Option<String>) -> Result<String, (StatusCode, String)> {
    let value = value.unwrap_or_default().to_ascii_lowercase();
    if value.len() > 200 || value.chars().any(char::is_control) {
        return Err((StatusCode::BAD_REQUEST, "Invalid venue filter.".into()));
    }
    Ok(value)
}

const VENUE_FILTER: &str = "(? = '' OR CASE WHEN contains(market, ':') THEN lower(split_part(market, ':', 1)) ELSE 'hyperliquid' END = ?)";

#[derive(Debug, Serialize)]
struct SnapshotSummary {
    date: String,
    position_count: u64,
    account_count: u64,
    market_count: u64,
    gross_exposure: f64,
    net_exposure: f64,
    long_exposure: f64,
    short_exposure: f64,
    estimated_unrealized_pnl: f64,
    equity: Option<f64>,
    equity_note: &'static str,
    reference_price_note: &'static str,
}

#[derive(Debug, Serialize)]
struct SnapshotPosition {
    account: String,
    market: String,
    venue: Option<String>,
    size: f64,
    entry_price: f64,
    source_notional: f64,
    estimated_reference_price: Option<f64>,
    estimated_unrealized_pnl: Option<f64>,
    liquidation_price: Option<f64>,
    leverage_type: String,
    leverage: Option<u32>,
    account_mode: String,
    price_provenance: &'static str,
}

#[derive(Debug, Serialize)]
struct SnapshotPositionsPage {
    date: String,
    total: u64,
    limit: u32,
    offset: u64,
    items: Vec<SnapshotPosition>,
    note: &'static str,
}

#[derive(Debug, Serialize)]
struct SnapshotAccount {
    account: String,
    position_count: u64,
    market_count: u64,
    gross_exposure: f64,
    net_exposure: f64,
    long_exposure: f64,
    short_exposure: f64,
    estimated_unrealized_pnl: f64,
}

#[derive(Debug, Serialize)]
struct SnapshotAccountsPage {
    date: String,
    total: u64,
    limit: u32,
    offset: u64,
    items: Vec<SnapshotAccount>,
    equity_note: &'static str,
}

fn snapshot_file(date: &str, dataset: &str) -> Result<PathBuf, (StatusCode, String)> {
    if date.len() != 10
        || !date.bytes().enumerate().all(|(i, b)| {
            if [4, 7].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "Snapshot date must use YYYY-MM-DD.".into(),
        ));
    }
    let path = PathBuf::from("data/raw/snapshots").join(format!("{dataset}_{date}.parquet"));
    if !path.is_file() {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Snapshot file is not ingested: {}", path.display()),
        ));
    }
    Ok(path)
}

fn sql_path(path: &std::path::Path) -> Result<String, (StatusCode, String)> {
    let absolute = path
        .canonicalize()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(absolute.to_string_lossy().replace('\'', "''"))
}

async fn snapshot_summary(
    Path(date): Path<String>,
    Query(query): Query<VenueQuery>,
) -> Result<Json<SnapshotSummary>, (StatusCode, String)> {
    let path = sql_path(&snapshot_file(&date, "positions")?)?;
    let venue = venue_filter(query.venue)?;
    let result = tokio::task::spawn_blocking(move || -> Result<SnapshotSummary, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        let q = format!("SELECT count(*), count(DISTINCT user), count(DISTINCT market), coalesce(sum(abs(notional)),0), coalesce(sum(size * notional / nullif(abs(size),0)),0), coalesce(sum(CASE WHEN size > 0 THEN abs(notional) ELSE 0 END),0), coalesce(sum(CASE WHEN size < 0 THEN abs(notional) ELSE 0 END),0), coalesce(sum(size * (notional / nullif(abs(size),0) - entry_price)),0) FROM read_parquet('{path}') WHERE {VENUE_FILTER}");
        let row = conn.query_row(&q, duckdb::params![venue, venue], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, f64>(3)?, r.get::<_, f64>(4)?, r.get::<_, f64>(5)?, r.get::<_, f64>(6)?, r.get::<_, f64>(7)?))).map_err(|e| e.to_string())?;
        Ok(SnapshotSummary { date, position_count: row.0 as u64, account_count: row.1 as u64, market_count: row.2 as u64, gross_exposure: row.3, net_exposure: row.4, long_exposure: row.5, short_exposure: row.6, estimated_unrealized_pnl: row.7, equity: None, equity_note: "Unavailable: account collateral scope has not been reconciled to these position rows.", reference_price_note: "Current reference price estimated from absolute source notional divided by absolute signed size; not an exchange mark price." })
    }).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?.map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e))?;
    Ok(Json(result))
}

async fn snapshot_positions(
    Path(date): Path<String>,
    Query(page): Query<PageQuery>,
) -> Result<Json<SnapshotPositionsPage>, (StatusCode, String)> {
    let path = sql_path(&snapshot_file(&date, "positions")?)?;
    if page
        .account
        .as_ref()
        .is_some_and(|a| a.len() > 80 || a.chars().any(char::is_control))
    {
        return Err((StatusCode::BAD_REQUEST, "Invalid account filter.".into()));
    }
    let limit = page.limit.unwrap_or(100).clamp(1, 500);
    let offset = page.offset.unwrap_or(0).min(10_000_000);
    let account = page.account.unwrap_or_default().to_ascii_lowercase();
    let venue = venue_filter(page.venue)?;
    let result = tokio::task::spawn_blocking(move || -> Result<SnapshotPositionsPage, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        let filter = format!(" WHERE (? = '' OR lower(user) = ?) AND {VENUE_FILTER}");
        let count_q = format!("SELECT count(*) FROM read_parquet('{path}'){filter}");
        let total: i64 = conn.query_row(&count_q, duckdb::params![account, account, venue, venue], |r| r.get(0)).map_err(|e| e.to_string())?;
        let query = format!("SELECT user, market, CAST(NULL AS VARCHAR), size, entry_price, notional, liquidation_price, coalesce(leverage_type,''), leverage, coalesce(account_mode,'') FROM read_parquet('{path}'){filter} ORDER BY user, market LIMIT {limit} OFFSET {offset}");
        let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
        let map_row = |r: &duckdb::Row| -> duckdb::Result<SnapshotPosition> {
            let size: f64 = r.get(3)?;
            let entry_price: f64 = r.get(4)?;
            let source_notional: f64 = r.get(5)?;
            let reference = if size.abs() > 0.0 { Some(source_notional.abs() / size.abs()) } else { None };
            Ok(SnapshotPosition { account: r.get(0)?, market: r.get(1)?, venue: r.get(2)?, size, entry_price, source_notional, estimated_reference_price: reference, estimated_unrealized_pnl: reference.map(|p| size * (p-entry_price)), liquidation_price: r.get(6)?, leverage_type: r.get(7)?, leverage: r.get::<_, Option<u32>>(8).unwrap_or(None), account_mode: r.get(9)?, price_provenance: "inferred from source notional / absolute size; not a verified mark" })
        };
        let items = stmt.query_map(duckdb::params![account, account, venue, venue], map_row).map_err(|e| e.to_string())?.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
        Ok(SnapshotPositionsPage { date, total: total as u64, limit, offset, items, note: "Historical snapshot rows are discrete observations. Equity and current exchange mark prices are not inferred." })
    }).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?.map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e))?;
    Ok(Json(result))
}

async fn snapshot_accounts(
    Path(date): Path<String>,
    Query(page): Query<PageQuery>,
) -> Result<Json<SnapshotAccountsPage>, (StatusCode, String)> {
    let path = sql_path(&snapshot_file(&date, "positions")?)?;
    if page
        .account
        .as_ref()
        .is_some_and(|q| q.len() > 80 || q.chars().any(char::is_control))
    {
        return Err((StatusCode::BAD_REQUEST, "Invalid account search.".into()));
    }
    let limit = page.limit.unwrap_or(50).clamp(1, 200);
    let offset = page.offset.unwrap_or(0).min(10_000_000);
    let search = page.account.unwrap_or_default().to_ascii_lowercase();
    let venue = venue_filter(page.venue)?;
    let result = tokio::task::spawn_blocking(move || -> Result<SnapshotAccountsPage, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        let filter = format!(" WHERE (? = '' OR contains(lower(user), ?)) AND {VENUE_FILTER}");
        let count_sql = format!("SELECT count(*) FROM (SELECT user FROM read_parquet('{path}'){filter} GROUP BY user)");
        let total: i64 = conn.query_row(&count_sql, duckdb::params![search, search, venue, venue], |r| r.get(0)).map_err(|e| e.to_string())?;
        let query = format!("SELECT user, count(*), count(DISTINCT market), sum(abs(notional)), sum(size * notional / nullif(abs(size),0)), sum(CASE WHEN size>0 THEN abs(notional) ELSE 0 END), sum(CASE WHEN size<0 THEN abs(notional) ELSE 0 END), sum(size * (notional/nullif(abs(size),0)-entry_price)) FROM read_parquet('{path}'){filter} GROUP BY user ORDER BY sum(abs(notional)) DESC LIMIT {limit} OFFSET {offset}");
        let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
        let map_row = |r: &duckdb::Row| -> duckdb::Result<SnapshotAccount> {
            Ok(SnapshotAccount {
                account: r.get(0)?,
                position_count: r.get::<_, i64>(1)? as u64,
                market_count: r.get::<_, i64>(2)? as u64,
                gross_exposure: r.get(3)?,
                net_exposure: r.get(4)?,
                long_exposure: r.get(5)?,
                short_exposure: r.get(6)?,
                estimated_unrealized_pnl: r.get(7)?,
            })
        };
        let items = stmt.query_map(duckdb::params![search, search, venue, venue], map_row).map_err(|e| e.to_string())?.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
        Ok(SnapshotAccountsPage {
            date,
            total: total as u64,
            limit,
            offset,
            items,
            equity_note: "Equity is omitted: account-value collateral scope has not been reconciled to these position rows.",
        })
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e))?;
    Ok(Json(result))
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({"status":"ok","service":"stresslab-api"}))
}

#[derive(Deserialize)]
struct DownloadRequest {
    path: String,
    #[serde(default)]
    sha256: Option<String>,
}
#[derive(Serialize)]
struct DownloadResult {
    path: String,
    bytes: u64,
    sha256: String,
    file: String,
    source_revision: String,
    rows: u64,
    schema: Vec<(String, String)>,
    schema_valid: bool,
}
async fn download_source(
    State(s): State<Arc<AppState>>,
    Json(req): Json<DownloadRequest>,
) -> Result<Json<DownloadResult>, (StatusCode, String)> {
    let path = req.path;
    let allowed = path.starts_with("snapshots/positions_")
        || path.starts_with("snapshots/account_values_")
        || path.starts_with("candles_1m/candles_1m_");
    if !allowed
        || !path.ends_with(".parquet")
        || path.contains("..")
        || path.contains('\\')
        || path.starts_with('/')
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "Only positions, account_values, or candles_1m Parquet files are allowed.".into(),
        ));
    }
    if path.len() > 160
        || !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_./-".contains(&c))
    {
        return Err((StatusCode::BAD_REQUEST, "Invalid source file path.".into()));
    }
    let source_url = format!(
        "https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir/resolve/main/{path}"
    );
    let mut response = s
        .client
        .get(&source_url)
        .send()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?
        .error_for_status()
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    if response.content_length().is_some_and(|n| n > 2_000_000_000) {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "File exceeds the 2 GB local ingestion limit.".into(),
        ));
    }
    let root = PathBuf::from("data/raw");
    let target = root.join(&path);
    let parent = target
        .parent()
        .ok_or((StatusCode::BAD_REQUEST, "Invalid file path.".into()))?;
    tokio::fs::create_dir_all(parent)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let temp = target.with_extension("parquet.partial");
    let mut file = tokio::fs::File::create(&temp)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let (mut hasher, mut bytes) = (Sha256::new(), 0u64);
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?
    {
        bytes += chunk.len() as u64;
        if bytes > 2_000_000_000 {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "File exceeds the 2 GB local ingestion limit.".into(),
            ));
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }
    file.flush()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    drop(file);
    let digest = hex::encode(hasher.finalize());
    if req
        .sha256
        .as_ref()
        .is_some_and(|expected| !expected.eq_ignore_ascii_case(&digest))
    {
        let _ = tokio::fs::remove_file(&temp).await;
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Downloaded source checksum does not match the Hugging Face manifest.".into(),
        ));
    }
    tokio::fs::rename(&temp, &target)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let conn = Connection::open_in_memory()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let local_path = target
        .canonicalize()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let sql_path = local_path.to_string_lossy().replace('\'', "''");
    let describe = format!("DESCRIBE SELECT * FROM read_parquet('{sql_path}')");
    let mut statement = conn.prepare(&describe).map_err(|e| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("Parquet inspection failed: {e}"),
        )
    })?;
    let schema = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
    let count_sql = format!("SELECT count(*) FROM read_parquet('{sql_path}')");
    let rows: u64 = conn
        .query_row(&count_sql, [], |row| row.get::<_, i64>(0))
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))? as u64;
    let names: Vec<&str> = schema.iter().map(|(name, _)| name.as_str()).collect();
    let required: &[&str] = if path.starts_with("snapshots/positions_") {
        &[
            "user",
            "market",
            "size",
            "notional",
            "entry_price",
            "liquidation_price",
            "leverage_type",
            "leverage",
            "funding_pnl",
            "account_value",
            "account_mode",
        ]
    } else if path.starts_with("snapshots/account_values_") {
        &[
            "user",
            "dex",
            "collateral_token",
            "account_value",
            "total_long_notional",
            "total_short_notional",
            "account_mode",
            "is_unified",
            "pm_ratio",
            "pm_avail_by_branch",
            "pm_total_account_value",
        ]
    } else {
        &[
            "minute",
            "coin",
            "dex",
            "asset_class",
            "open",
            "high",
            "low",
            "close",
            "volume",
        ]
    };
    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|name| !names.contains(name))
        .collect();
    if !missing.is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            format!(
                "Source schema is missing required columns: {}. Raw file retained at data/raw/{path}.",
                missing.join(", ")
            ),
        ));
    }
    Ok(Json(DownloadResult {
        path: path.clone(),
        bytes,
        sha256: digest,
        file: format!("data/raw/{path}"),
        source_revision: "main (mutable; source SHA-256 recorded locally)".into(),
        rows,
        schema,
        schema_valid: true,
    }))
}

fn build_router(state: Arc<AppState>, cors_origins: Vec<HeaderValue>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(cors_origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::CONTENT_TYPE]);
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/dataset/discover", get(discover))
        .route("/api/v1/dataset/download", post(download_source))
        .route("/api/v1/snapshots/{date}/summary", get(snapshot_summary))
        .route(
            "/api/v1/snapshots/{date}/positions",
            get(snapshot_positions),
        )
        .route("/api/v1/snapshots/{date}/accounts", get(snapshot_accounts))
        .route(
            "/api/v1/snapshots/{date}/analytics",
            get(analytics::snapshot_analytics),
        )
        .route("/api/v1/simulations", post(simulate_handler))
        .route("/api/v1/explorer/snapshots", get(explorer::snapshots))
        .route("/api/v1/explorer/{date}/{resource}", get(explorer::rows))
        .route("/api/v1/workspace/preview", post(workspace::preview))
        .route(
            "/api/v1/analytics/leverage-sensitivity",
            post(stress_lab::sensitivity),
        )
        .route(
            "/api/v1/analytics/reverse-stress",
            post(stress_lab::reverse),
        )
        .route("/api/v1/reports", get(reports::list).post(reports::create))
        .route("/api/v1/reports/{id}", get(reports::get))
        .route("/api/v1/reports/{id}/export/{format}", get(reports::export))
        .route("/api/v1/prices/resolve", post(resolve_price_handler))
        .route(
            "/api/v1/scenarios",
            get(scenarios::list).post(scenarios::create),
        )
        .route("/api/v1/scenarios/import", post(scenarios::create))
        .route("/api/v1/scenarios/reset", post(scenarios::reset))
        .route("/api/v1/scenarios/preview", post(scenarios::preview))
        .route(
            "/api/v1/scenarios/{id}",
            get(scenarios::get)
                .patch(scenarios::update)
                .delete(scenarios::delete),
        )
        .route(
            "/api/v1/scenarios/{id}/duplicate",
            post(scenarios::duplicate),
        )
        .route("/api/v1/scenarios/{id}/rename", patch(scenarios::rename))
        .route("/api/v1/scenarios/{id}/export", get(scenarios::export))
        .route("/api/v1/scenarios/{id}/versions", get(scenarios::versions))
        .route(
            "/api/v1/scenarios/{id}/versions/{version}/restore",
            post(scenarios::restore_version),
        )
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

#[tokio::main]
async fn main() {
    let port = std::env::var("STRESSLAB_API_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8787);
    let bind_ip = std::env::var("STRESSLAB_API_BIND")
        .unwrap_or_else(|_| "127.0.0.1".into())
        .parse::<IpAddr>()
        .expect("STRESSLAB_API_BIND must be an IP address");
    let cors_origins = std::env::var("STRESSLAB_WEB_ORIGINS")
        .unwrap_or_else(|_| "http://localhost:3000,http://127.0.0.1:3000".into())
        .split(',')
        .filter_map(|origin| HeaderValue::from_str(origin.trim()).ok())
        .collect::<Vec<_>>();
    let state = Arc::new(AppState {
        client: reqwest::Client::builder()
            .user_agent("StressLab/0.1 (local dataset discovery)")
            .build()
            .expect("HTTP client"),
        scenario_db_path: std::env::var_os("STRESSLAB_SCENARIO_DB")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("data/stresslab.sqlite")),
    });
    let app = build_router(state, cors_origins);
    let addr = SocketAddr::new(bind_ip, port);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind local API");
    println!("StressLab API listening on http://{addr}");
    axum::serve(listener, app).await.expect("serve API");
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pos(size: f64) -> Position {
        Position {
            market: "BTC".into(),
            size,
            entry_price: 100.0,
            reference_price: 100.0,
            liquidation_price: None,
            venue: None,
        }
    }
    #[test]
    fn long_short_pnl_preserves_sign() {
        let mut shocks = BTreeMap::new();
        shocks.insert("BTC".into(), -0.1);
        let out = simulate(SimulationRequest {
            positions: vec![pos(2.0), pos(-1.0)],
            shocks,
            account_equity: Some(100.0),
            collateral_scope_verified: true,
        })
        .unwrap();
        assert_eq!(out.pnl_change, -10.0);
        assert_eq!(out.stressed_equity, Some(90.0));
    }
    #[test]
    fn equity_hidden_without_verified_scope() {
        let out = simulate(SimulationRequest {
            positions: vec![pos(1.0)],
            shocks: BTreeMap::new(),
            account_equity: Some(100.0),
            collateral_scope_verified: false,
        })
        .unwrap();
        assert!(out.stressed_equity.is_none());
    }
    #[test]
    fn reject_total_loss_and_invalid_price() {
        let mut shocks = BTreeMap::new();
        shocks.insert("BTC".into(), -1.0);
        assert!(
            simulate(SimulationRequest {
                positions: vec![pos(1.0)],
                shocks,
                account_equity: None,
                collateral_scope_verified: false
            })
            .is_err()
        );
    }
    #[test]
    fn simulation_reports_threshold_crossing_under_shock() {
        let mut shocks = BTreeMap::new();
        shocks.insert("BTC".into(), -0.25);
        let mut long = pos(1.0);
        long.liquidation_price = Some(80.0);
        let out = simulate(SimulationRequest {
            positions: vec![long],
            shocks,
            account_equity: None,
            collateral_scope_verified: false,
        })
        .unwrap();
        let p = &out.positions[0];
        assert_eq!(p.threshold_crossed_baseline, Some(false));
        assert_eq!(p.threshold_crossed_stressed, Some(true));
        assert!(p.stressed_liquidation_distance_pct.unwrap() < 0.0);
    }
    #[test]
    fn flat_scenario_preserves_equity() {
        let out = simulate(SimulationRequest {
            positions: vec![pos(1.0)],
            shocks: BTreeMap::new(),
            account_equity: Some(100.0),
            collateral_scope_verified: true,
        })
        .unwrap();
        assert_eq!(out.pnl_change, 0.0);
        assert_eq!(out.stressed_equity, Some(100.0));
    }
    #[tokio::test]
    async fn cors_preflight_allows_post_json() {
        let state = Arc::new(AppState {
            client: reqwest::Client::new(),
            scenario_db_path: PathBuf::from("/tmp/stresslab-test.sqlite"),
        });
        let app = build_router(
            state,
            vec![HeaderValue::from_static("http://localhost:3000")],
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let res = client
            .request(Method::OPTIONS, format!("http://{addr}/api/v1/simulations"))
            .header("origin", "http://localhost:3000")
            .header("access-control-request-method", "POST")
            .header("access-control-request-headers", "content-type")
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some("http://localhost:3000")
        );
        assert!(res.headers().get("access-control-allow-methods").is_some());
        assert!(res.headers().get("access-control-allow-headers").is_some());
    }
}

#[cfg(test)]
mod test_suites;
