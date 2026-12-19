use axum::{
    Json,
    extract::{Path, Query},
    http::StatusCode,
};
use duckdb::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

type ApiError = (StatusCode, String);

#[derive(Serialize)]
pub struct Snapshot {
    date: String,
    positions: bool,
    account_values: bool,
}

pub async fn snapshots() -> Result<Json<Vec<Snapshot>>, ApiError> {
    let mut dates = BTreeSet::new();
    if let Ok(files) = std::fs::read_dir("data/raw/snapshots") {
        for file in files.flatten() {
            if let Some(date) = file
                .file_name()
                .to_str()
                .and_then(|n| n.strip_prefix("positions_"))
                .and_then(|n| n.strip_suffix(".parquet"))
                .filter(|d| d.len() == 10 && d.bytes().all(|c| c.is_ascii_digit() || c == b'-'))
            {
                dates.insert(date.to_owned());
            }
        }
    }
    Ok(Json(
        dates
            .into_iter()
            .rev()
            .map(|date| Snapshot {
                account_values: std::path::Path::new(&format!(
                    "data/raw/snapshots/account_values_{date}.parquet"
                ))
                .is_file(),
                positions: true,
                date,
            })
            .collect(),
    ))
}

#[derive(Deserialize, Default)]
pub struct Filters {
    limit: Option<u32>,
    offset: Option<u64>,
    sort: Option<String>,
    direction: Option<String>,
    search: Option<String>,
    account: Option<String>,
    market: Option<String>,
    venue: Option<String>,
}

#[derive(Serialize)]
pub struct Row {
    account: Option<String>,
    market: Option<String>,
    venue: Option<String>,
    position_count: i64,
    account_count: i64,
    market_count: i64,
    gross_exposure: f64,
    net_exposure: f64,
    long_exposure: f64,
    short_exposure: f64,
    quantity: Option<f64>,
    entry_price: Option<f64>,
    reference_price: Option<f64>,
    liquidation_price: Option<f64>,
    account_mode: Option<String>,
    leverage: Option<f64>,
}

#[derive(Serialize)]
pub struct Page {
    date: String,
    total: u64,
    limit: u32,
    offset: u64,
    venues: Vec<String>,
    items: Vec<Row>,
}

pub async fn rows(
    Path((date, resource)): Path<(String, String)>,
    Query(filters): Query<Filters>,
) -> Result<Json<Page>, ApiError> {
    let path = crate::sql_path(&crate::snapshot_file(&date, "positions")?)?;
    if !matches!(resource.as_str(), "accounts" | "positions" | "markets") {
        return Err((StatusCode::NOT_FOUND, "Unknown explorer resource.".into()));
    }
    let sort = filters.sort.as_deref().unwrap_or("gross_exposure");
    if !matches!(
        sort,
        "account"
            | "market"
            | "venue"
            | "position_count"
            | "account_count"
            | "market_count"
            | "gross_exposure"
            | "net_exposure"
            | "quantity"
            | "reference_price"
    ) {
        return Err((StatusCode::BAD_REQUEST, "Unsupported sort field.".into()));
    }
    let direction = match filters.direction.as_deref().unwrap_or("desc") {
        "asc" => "ASC",
        "desc" => "DESC",
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                "Sort direction must be asc or desc.".into(),
            ));
        }
    };
    let sort = sort.to_owned();
    let limit = filters.limit.unwrap_or(100).clamp(1, 500);
    let offset = filters.offset.unwrap_or(0).min(100_000_000);
    let account = filters.account.unwrap_or_default().to_ascii_lowercase();
    let market = filters.market.unwrap_or_default().to_ascii_lowercase();
    let venue = filters.venue.unwrap_or_default().to_ascii_lowercase();
    let search = filters.search.unwrap_or_default().to_ascii_lowercase();
    if [&account, &market, &venue, &search]
        .iter()
        .any(|s| s.len() > 200 || s.chars().any(char::is_control))
    {
        return Err((StatusCode::BAD_REQUEST, "Invalid explorer filter.".into()));
    }
    let spec = QuerySpec {
        path,
        date,
        resource,
        sort,
        direction,
        limit,
        offset,
        account,
        market,
        venue,
        search,
    };
    let page = tokio::task::spawn_blocking(move || query_rows(spec))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
    Ok(Json(page))
}

struct QuerySpec {
    path: String,
    date: String,
    resource: String,
    sort: String,
    direction: &'static str,
    limit: u32,
    offset: u64,
    account: String,
    market: String,
    venue: String,
    search: String,
}

fn query_rows(spec: QuerySpec) -> duckdb::Result<Page> {
    let QuerySpec {
        path,
        date,
        resource,
        sort,
        direction,
        limit,
        offset,
        account,
        market,
        venue,
        search,
    } = spec;
    let conn = Connection::open_in_memory()?;
    let base = format!(
        "WITH source AS (
            SELECT \"user\" AS account, market,
                CASE WHEN contains(market, ':') THEN lower(split_part(market, ':', 1)) ELSE 'hyperliquid' END AS venue,
                CAST(size AS DOUBLE) AS quantity, CAST(entry_price AS DOUBLE) AS entry_price,
                abs(CAST(notional AS DOUBLE)) / nullif(abs(CAST(size AS DOUBLE)), 0) AS reference_price,
                CAST(liquidation_price AS DOUBLE) AS liquidation_price,
                coalesce(account_mode, 'unknown') AS account_mode, CAST(leverage AS DOUBLE) AS leverage,
                abs(CAST(notional AS DOUBLE)) AS gross_exposure,
                sign(CAST(size AS DOUBLE)) * abs(CAST(notional AS DOUBLE)) AS net_exposure
            FROM read_parquet('{path}')
        ), filtered AS (
            SELECT * FROM source WHERE
            (? = '' OR lower(account) = ?) AND (? = '' OR lower(market) = ?)
            AND (? = '' OR venue = ?)
        )"
    );
    let projection = match resource.as_str() {
        "accounts" => "SELECT account, NULL::VARCHAR AS market, NULL::VARCHAR AS venue,
            count(*) AS position_count, 1::BIGINT AS account_count, count(DISTINCT market) AS market_count,
            sum(gross_exposure) AS gross_exposure, sum(net_exposure) AS net_exposure,
            sum(greatest(net_exposure, 0)) AS long_exposure, sum(greatest(-net_exposure, 0)) AS short_exposure,
            NULL::DOUBLE AS quantity, NULL::DOUBLE AS entry_price, NULL::DOUBLE AS reference_price,
            NULL::DOUBLE AS liquidation_price, NULL::VARCHAR AS account_mode, NULL::DOUBLE AS leverage
            FROM filtered GROUP BY account",
        "markets" => "SELECT NULL::VARCHAR AS account, market, venue,
            count(*) AS position_count, count(DISTINCT account) AS account_count, 1::BIGINT AS market_count,
            sum(gross_exposure) AS gross_exposure, sum(net_exposure) AS net_exposure,
            sum(greatest(net_exposure, 0)) AS long_exposure, sum(greatest(-net_exposure, 0)) AS short_exposure,
            NULL::DOUBLE AS quantity, NULL::DOUBLE AS entry_price,
            sum(gross_exposure) / nullif(sum(abs(quantity)), 0) AS reference_price,
            NULL::DOUBLE AS liquidation_price, NULL::VARCHAR AS account_mode, NULL::DOUBLE AS leverage
            FROM filtered GROUP BY market, venue",
        _ => "SELECT account, market, venue, 1::BIGINT AS position_count, 1::BIGINT AS account_count,
            1::BIGINT AS market_count, gross_exposure, net_exposure,
            greatest(net_exposure, 0) AS long_exposure, greatest(-net_exposure, 0) AS short_exposure,
            quantity, entry_price, reference_price, liquidation_price, account_mode, leverage FROM filtered",
    };
    let result_cte = format!("{base}, results AS ({projection}), searched AS (
        SELECT * FROM results WHERE ? = '' OR contains(lower(concat_ws(' ', account, market, venue)), ?)
    )");
    let args = params![
        account, account, market, market, venue, venue, search, search
    ];
    let total: i64 = conn.query_row(
        &format!("{result_cte} SELECT count(*) FROM searched"),
        args,
        |r| r.get(0),
    )?;
    let query = format!("{result_cte} SELECT account, market, venue, position_count, account_count,
        market_count, gross_exposure, net_exposure, long_exposure, short_exposure, quantity, entry_price,
        reference_price, liquidation_price, account_mode, leverage FROM searched
        ORDER BY {sort} {direction} NULLS LAST, account NULLS LAST, market NULLS LAST LIMIT {limit} OFFSET {offset}");
    let mut statement = conn.prepare(&query)?;
    let items = statement
        .query_map(
            params![
                account, account, market, market, venue, venue, search, search
            ],
            |r| {
                Ok(Row {
                    account: r.get(0)?,
                    market: r.get(1)?,
                    venue: r.get(2)?,
                    position_count: r.get(3)?,
                    account_count: r.get(4)?,
                    market_count: r.get(5)?,
                    gross_exposure: r.get(6)?,
                    net_exposure: r.get(7)?,
                    long_exposure: r.get(8)?,
                    short_exposure: r.get(9)?,
                    quantity: r.get(10)?,
                    entry_price: r.get(11)?,
                    reference_price: r.get(12)?,
                    liquidation_price: r.get(13)?,
                    account_mode: r.get(14)?,
                    leverage: r.get(15)?,
                })
            },
        )?
        .collect::<duckdb::Result<Vec<_>>>()?;
    let mut venues_stmt = conn.prepare(&format!("SELECT DISTINCT
        CASE WHEN contains(market, ':') THEN lower(split_part(market, ':', 1)) ELSE 'hyperliquid' END AS venue
        FROM read_parquet('{path}') ORDER BY venue"))?;
    let venues = venues_stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<duckdb::Result<Vec<_>>>()?;
    Ok(Page {
        date,
        total: total as u64,
        limit,
        offset,
        venues,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_queries_filter_sort_and_page_real_parquet() {
        let path =
            std::env::temp_dir().join(format!("stresslab-explorer-{}.parquet", std::process::id()));
        let path = path.to_string_lossy().replace('\'', "''");
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(&format!(r#"COPY (SELECT * FROM (VALUES
            ('wallet-a', 'BTC', 2.0, 90.0, 200.0, NULL, 'cross', 3.0),
            ('wallet-b', 'BTC', -1.0, 95.0, 100.0, NULL, 'cross', 2.0),
            ('wallet-a', 'xyz:ABC', 1.0, 40.0, 50.0, NULL, 'isolated', 1.0)
        ) AS t("user", market, size, entry_price, notional, liquidation_price, account_mode, leverage))
        TO '{path}' (FORMAT PARQUET)"#)).unwrap();
        let spec = |resource: &str| QuerySpec {
            path: path.clone(),
            date: "2025-12-15".into(),
            resource: resource.into(),
            sort: "gross_exposure".into(),
            direction: "DESC",
            limit: 1,
            offset: 0,
            account: String::new(),
            market: String::new(),
            venue: String::new(),
            search: String::new(),
        };
        let accounts = query_rows(spec("accounts")).unwrap();
        assert_eq!(accounts.total, 2);
        assert_eq!(accounts.items[0].gross_exposure, 250.0);
        assert_eq!(accounts.venues, vec!["hyperliquid", "xyz"]);
        let mut positions = spec("positions");
        positions.venue = "hyperliquid".into();
        positions.offset = 1;
        let positions = query_rows(positions).unwrap();
        assert_eq!(positions.total, 2);
        assert_eq!(positions.items[0].net_exposure, -100.0);
        let mut markets = spec("markets");
        markets.search = "xyz".into();
        let markets = query_rows(markets).unwrap();
        assert_eq!(markets.total, 1);
        assert_eq!(markets.items[0].market.as_deref(), Some("xyz:ABC"));
        std::fs::remove_file(path).unwrap();
    }
}
