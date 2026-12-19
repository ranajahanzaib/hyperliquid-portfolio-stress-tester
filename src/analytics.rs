use axum::{
    Json,
    extract::{Path, Query},
    http::StatusCode,
};
use duckdb::Connection;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Debug, Deserialize)]
pub struct AnalyticsQuery {
    pub account: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ExposureMetrics {
    pub position_count: u64,
    pub gross_exposure: f64,
    pub net_exposure: f64,
    pub long_exposure: f64,
    pub short_exposure: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExposureBreakdown {
    pub key: String,
    #[serde(flatten)]
    pub metrics: ExposureMetrics,
}

#[derive(Debug, Clone, Serialize)]
pub struct LargestPosition {
    pub market: String,
    pub gross_exposure: f64,
    pub side: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct CollateralScopeResult {
    pub scope: String,
    pub collateral_token: Option<String>,
    pub margin_mode: String,
    pub venue: String,
    pub equity: Option<f64>,
    pub verified: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortfolioAnalytics {
    pub snapshot_date: String,
    pub account: String,
    pub metrics: ExposureMetrics,
    pub effective_gross_leverage: Option<f64>,
    pub effective_net_leverage: Option<f64>,
    pub concentration_hhi: Option<f64>,
    pub largest_position: Option<LargestPosition>,
    pub equity: Option<f64>,
    pub equity_verified: bool,
    pub collateral_scopes: Vec<CollateralScopeResult>,
    pub groupings: BTreeMap<String, Vec<ExposureBreakdown>>,
    pub category_source: String,
}

#[derive(Debug)]
struct MarketAggregate {
    market: String,
    margin_mode: String,
    leverage: String,
    metrics: ExposureMetrics,
    long_position_count: u64,
    short_position_count: u64,
    largest_position_exposure: f64,
    largest_position_side: &'static str,
}

#[derive(Debug)]
struct AccountValueRow {
    dex: String,
    collateral: String,
    margin_mode: String,
    unified: Option<bool>,
    account_value: Option<f64>,
    pm_account_value: Option<f64>,
}

fn error(status: StatusCode, message: impl ToString) -> (StatusCode, String) {
    (status, message.to_string())
}

fn quote_path(path: &std::path::Path) -> Result<String, (StatusCode, String)> {
    let absolute = path
        .canonicalize()
        .map_err(|e| error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(absolute.to_string_lossy().replace('\'', "''"))
}

pub(crate) fn source_venue(market: &str) -> (String, String) {
    if let Some((dex, _)) = market.split_once(':') {
        (dex.to_ascii_lowercase(), dex.to_ascii_lowercase())
    } else {
        ("hyperliquid".into(), String::new())
    }
}

fn normalized_mode(value: &str) -> &'static str {
    let mode = value.to_ascii_lowercase();
    if mode.contains("isolated") {
        "isolated"
    } else if mode.contains("portfolio") || mode == "pm" {
        "portfolio"
    } else if mode.contains("unified") || mode.contains("multi") {
        "unified"
    } else if mode.contains("cross") {
        "cross"
    } else {
        "unknown"
    }
}

pub(crate) fn category_map() -> BTreeMap<String, String> {
    std::fs::read_to_string("config/market-categories.json")
        .ok()
        .and_then(|json| serde_json::from_str::<BTreeMap<String, String>>(&json).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|(market, category)| (market.to_ascii_uppercase(), category))
        .collect()
}

fn add_metric(map: &mut BTreeMap<String, ExposureMetrics>, key: String, metrics: &ExposureMetrics) {
    let entry = map.entry(key).or_default();
    entry.position_count += metrics.position_count;
    entry.gross_exposure += metrics.gross_exposure;
    entry.net_exposure += metrics.net_exposure;
    entry.long_exposure += metrics.long_exposure;
    entry.short_exposure += metrics.short_exposure;
}

fn breakdown(map: BTreeMap<String, ExposureMetrics>) -> Vec<ExposureBreakdown> {
    map.into_iter()
        .map(|(key, metrics)| ExposureBreakdown { key, metrics })
        .collect()
}

fn account_values(
    conn: &Connection,
    file: &str,
    user: &str,
) -> Result<Vec<AccountValueRow>, (StatusCode, String)> {
    let mut stmt = conn.prepare(&format!("SELECT coalesce(dex,''), coalesce(collateral_token,''), coalesce(account_mode,''), is_unified, account_value, pm_total_account_value FROM read_parquet('{file}') WHERE user = ?"))
        .map_err(|e| error(StatusCode::UNPROCESSABLE_ENTITY, e))?;
    stmt.query_map([user], |row| {
        Ok(AccountValueRow {
            dex: row.get(0)?,
            collateral: row.get(1)?,
            margin_mode: row.get(2)?,
            unified: row.get(3)?,
            account_value: row.get(4)?,
            pm_account_value: row.get(5)?,
        })
    })
    .map_err(|e| error(StatusCode::UNPROCESSABLE_ENTITY, e))?
    .collect::<Result<Vec<_>, _>>()
    .map_err(|e| error(StatusCode::UNPROCESSABLE_ENTITY, e))
}

fn calculate_scopes(
    markets: &[MarketAggregate],
    rows: &[AccountValueRow],
) -> Vec<CollateralScopeResult> {
    let mut scopes: BTreeMap<String, (String, String, Vec<&MarketAggregate>)> = BTreeMap::new();
    for market in markets {
        let mode = normalized_mode(&market.margin_mode).to_owned();
        let (market_venue, _) = source_venue(&market.market);
        let scope = match mode.as_str() {
            "unified" => "unified:account".to_owned(),
            "portfolio" => "portfolio:account".to_owned(),
            "isolated" => format!("isolated:{market_venue}:{}", market.market),
            _ => format!("{mode}:{market_venue}"),
        };
        let venue = if mode == "unified" || mode == "portfolio" {
            "account".to_owned()
        } else {
            market_venue
        };
        scopes
            .entry(scope)
            .or_insert_with(|| (mode, venue, Vec::new()))
            .2
            .push(market);
    }

    let mut result = Vec::new();
    for (scope, (mode, venue, positions)) in scopes {
        let candidates: Vec<&AccountValueRow> = match mode.as_str() {
            "unified" => {
                let candidates: Vec<_> = rows
                    .iter()
                    .filter(|row| row.unified == Some(true) && row.account_value.is_some())
                    .collect();
                if candidates.len() == 1 {
                    candidates
                } else {
                    Vec::new()
                }
            }
            "cross" => {
                let (_, dex) = source_venue(&positions[0].market);
                let candidates: Vec<_> = rows
                    .iter()
                    .filter(|row| {
                        row.dex.eq_ignore_ascii_case(&dex)
                            && normalized_mode(&row.margin_mode) == "cross"
                            && row.unified != Some(true)
                            && row.account_value.is_some()
                    })
                    .collect();
                if candidates.len() == 1 {
                    candidates
                } else {
                    Vec::new()
                }
            }
            "portfolio" => {
                let candidates: Vec<_> = rows
                    .iter()
                    .filter(|row| {
                        normalized_mode(&row.margin_mode) == "portfolio"
                            && row.pm_account_value.is_some()
                    })
                    .collect();
                if candidates.len() == 1 {
                    candidates
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        };
        let candidate = candidates.first().copied();
        let value = candidate.and_then(|row| {
            if mode == "portfolio" {
                row.pm_account_value
            } else {
                row.account_value
            }
        });
        let verified = candidates.len() == 1 && value.is_some_and(f64::is_finite);
        let equity = verified.then_some(value.unwrap_or_default());
        let collateral_token = candidate.map(|row| row.collateral.clone());
        let scope = if let Some(token) = &collateral_token {
            format!("{scope}:{token}")
        } else {
            scope
        };
        let note = if verified {
            "Matched one account-value row to this verified collateral scope.".to_owned()
        } else if mode == "isolated" {
            "Unavailable: source account values do not identify the isolated market collateral scope.".to_owned()
        } else if mode == "unknown" {
            "Unavailable: position margin mode is unrecognized.".to_owned()
        } else {
            "Unavailable: account-value rows do not resolve to one unique collateral scope."
                .to_owned()
        };
        result.push(CollateralScopeResult {
            scope,
            collateral_token,
            margin_mode: mode,
            venue,
            equity,
            verified,
            note,
        });
    }
    result
}

pub async fn snapshot_analytics(
    Path(date): Path<String>,
    Query(query): Query<AnalyticsQuery>,
) -> Result<Json<PortfolioAnalytics>, (StatusCode, String)> {
    if query.account.trim().is_empty()
        || query.account.len() > 80
        || query.account.chars().any(char::is_control)
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Account must be a non-empty exact wallet identifier of at most 80 characters.",
        ));
    }
    if date.len() != 10
        || !date.bytes().enumerate().all(|(i, byte)| {
            if [4, 7].contains(&i) {
                byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        })
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Snapshot date must use YYYY-MM-DD.",
        ));
    }
    let positions_path =
        PathBuf::from("data/raw/snapshots").join(format!("positions_{date}.parquet"));
    if !positions_path.is_file() {
        return Err(error(
            StatusCode::NOT_FOUND,
            format!(
                "Snapshot positions file is not ingested: {}",
                positions_path.display()
            ),
        ));
    }
    let positions_file = quote_path(&positions_path)?;
    let account_values_path =
        PathBuf::from("data/raw/snapshots").join(format!("account_values_{date}.parquet"));
    let conn =
        Connection::open_in_memory().map_err(|e| error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let mut stmt = conn.prepare(&format!("SELECT market, coalesce(account_mode,'unknown'), coalesce(CAST(leverage AS VARCHAR),'unknown'), count(*), coalesce(sum(abs(notional)),0), coalesce(sum(CASE WHEN size > 0 THEN abs(notional) ELSE 0 END),0), coalesce(sum(CASE WHEN size < 0 THEN abs(notional) ELSE 0 END),0), coalesce(sum(CASE WHEN size > 0 THEN abs(notional) WHEN size < 0 THEN -abs(notional) ELSE 0 END),0), count(*) FILTER (WHERE size > 0), count(*) FILTER (WHERE size < 0), coalesce(max(abs(notional)) FILTER (WHERE size > 0),0), coalesce(max(abs(notional)) FILTER (WHERE size < 0),0) FROM read_parquet('{positions_file}') WHERE user = ? GROUP BY market, account_mode, leverage ORDER BY market, account_mode, leverage"))
        .map_err(|e| error(StatusCode::UNPROCESSABLE_ENTITY, e))?;
    let markets: Vec<MarketAggregate> = stmt
        .query_map([&query.account], |row| {
            Ok(MarketAggregate {
                market: row.get(0)?,
                margin_mode: row.get(1)?,
                leverage: row.get(2)?,
                metrics: ExposureMetrics {
                    position_count: row.get::<_, i64>(3)? as u64,
                    gross_exposure: row.get(4)?,
                    long_exposure: row.get(5)?,
                    short_exposure: row.get(6)?,
                    net_exposure: row.get(7)?,
                },
                long_position_count: row.get::<_, i64>(8)? as u64,
                short_position_count: row.get::<_, i64>(9)? as u64,
                largest_position_exposure: row.get::<_, f64>(10)?.max(row.get(11)?),
                largest_position_side: if row.get::<_, f64>(10)? >= row.get(11)? {
                    "long"
                } else {
                    "short"
                },
            })
        })
        .map_err(|e| error(StatusCode::UNPROCESSABLE_ENTITY, e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| error(StatusCode::UNPROCESSABLE_ENTITY, e))?;
    if markets.is_empty() {
        return Err(error(
            StatusCode::NOT_FOUND,
            "No positions found for this account and snapshot.",
        ));
    }

    let mut metrics = ExposureMetrics::default();
    let mut grouped: BTreeMap<String, BTreeMap<String, ExposureMetrics>> = BTreeMap::new();
    let mut market_totals: BTreeMap<String, ExposureMetrics> = BTreeMap::new();
    let categories = category_map();
    for row in &markets {
        metrics.position_count += row.metrics.position_count;
        metrics.gross_exposure += row.metrics.gross_exposure;
        metrics.net_exposure += row.metrics.net_exposure;
        metrics.long_exposure += row.metrics.long_exposure;
        metrics.short_exposure += row.metrics.short_exposure;
        add_metric(&mut market_totals, row.market.clone(), &row.metrics);
        let (venue, _) = source_venue(&row.market);
        add_metric(
            grouped.entry("venue".into()).or_default(),
            venue,
            &row.metrics,
        );
        add_metric(
            grouped.entry("margin_mode".into()).or_default(),
            normalized_mode(&row.margin_mode).into(),
            &row.metrics,
        );
        add_metric(
            grouped.entry("configured_leverage".into()).or_default(),
            row.leverage.clone(),
            &row.metrics,
        );
        let coin = row
            .market
            .rsplit(':')
            .next()
            .unwrap_or(&row.market)
            .to_ascii_uppercase();
        let category = categories
            .get(&coin)
            .cloned()
            .unwrap_or_else(|| "unclassified".into());
        add_metric(
            grouped.entry("category".into()).or_default(),
            category,
            &row.metrics,
        );
    }
    grouped.insert("market".into(), market_totals.clone());
    let mut side = BTreeMap::new();
    if metrics.long_exposure > 0.0 {
        side.insert(
            "long".into(),
            ExposureMetrics {
                position_count: markets.iter().map(|row| row.long_position_count).sum(),
                gross_exposure: metrics.long_exposure,
                net_exposure: metrics.long_exposure,
                long_exposure: metrics.long_exposure,
                short_exposure: 0.0,
            },
        );
    }
    if metrics.short_exposure > 0.0 {
        side.insert(
            "short".into(),
            ExposureMetrics {
                position_count: markets.iter().map(|row| row.short_position_count).sum(),
                gross_exposure: metrics.short_exposure,
                net_exposure: -metrics.short_exposure,
                long_exposure: 0.0,
                short_exposure: metrics.short_exposure,
            },
        );
    }
    grouped.insert("side".into(), side);
    let total_gross = metrics.gross_exposure;
    let concentration_hhi = (total_gross > 0.0).then(|| {
        market_totals
            .values()
            .map(|v| (v.gross_exposure / total_gross).powi(2))
            .sum()
    });
    let largest_position = markets
        .iter()
        .max_by(|a, b| {
            a.largest_position_exposure
                .total_cmp(&b.largest_position_exposure)
        })
        .map(|row| LargestPosition {
            market: row.market.clone(),
            gross_exposure: row.largest_position_exposure,
            side: row.largest_position_side,
        });
    let source_rows = if account_values_path.exists() {
        account_values(&conn, &quote_path(&account_values_path)?, &query.account)?
    } else {
        Vec::new()
    };
    let collateral_scopes = calculate_scopes(&markets, &source_rows);
    let scope_matches =
        !collateral_scopes.is_empty() && collateral_scopes.iter().all(|scope| scope.verified);
    let total_equity: f64 = collateral_scopes
        .iter()
        .filter_map(|scope| scope.equity)
        .sum();
    let equity_verified = scope_matches && total_equity.is_finite();
    let equity = equity_verified.then_some(total_equity);
    let effective_gross_leverage = equity
        .filter(|value| *value > 0.0)
        .map(|value| metrics.gross_exposure / value);
    let effective_net_leverage = equity
        .filter(|value| *value > 0.0)
        .map(|value| metrics.net_exposure.abs() / value);
    Ok(Json(PortfolioAnalytics {
        snapshot_date: date,
        account: query.account,
        metrics,
        effective_gross_leverage,
        effective_net_leverage,
        concentration_hhi,
        largest_position,
        equity,
        equity_verified,
        collateral_scopes,
        groupings: grouped
            .into_iter()
            .map(|(key, values)| (key, breakdown(values)))
            .collect(),
        category_source: "config/market-categories.json; unmatched markets are unclassified".into(),
    }))
}
