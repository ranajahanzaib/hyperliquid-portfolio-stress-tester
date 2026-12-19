use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use stresslab_domain::{DomainError, Market, MarketId, ResolvedShock, ShockScope, StressScenario};

const PRESETS: &str = include_str!("../scenarios/presets.json");

#[derive(Debug, Clone, Serialize)]
pub struct ScenarioRecord {
    pub scenario: StressScenario,
    pub builtin: bool,
    pub version: u64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScenarioVersion {
    pub version: u64,
    pub created_at_ms: i64,
    pub scenario: StressScenario,
}

#[derive(Debug, Deserialize)]
pub struct ScenarioUpdate {
    pub name: Option<String>,
    pub description: Option<Option<String>>,
    pub shocks: Option<Vec<stresslab_domain::MarketShock>>,
}

#[derive(Debug, Deserialize)]
pub struct RenameRequest {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct DuplicateRequest {
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PreviewRequest {
    pub scenario: StressScenario,
    pub markets: Vec<PreviewMarket>,
}

#[derive(Debug, Deserialize)]
pub struct PreviewMarket {
    pub id: MarketId,
    pub venue: String,
    pub category: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PreviewResult {
    pub market_id: MarketId,
    pub shock: f64,
    pub source: Option<ShockScope>,
}

static DUPLICATE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn api_error(error: impl ToString) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

fn invalid(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::UNPROCESSABLE_ENTITY, message.into())
}

fn open(path: &PathBuf) -> Result<Connection, (StatusCode, String)> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(api_error)?;
    }
    let conn = Connection::open(path).map_err(api_error)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(api_error)?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
        CREATE TABLE IF NOT EXISTS scenarios (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, document TEXT NOT NULL, builtin INTEGER NOT NULL,
            version INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS scenario_versions (
            scenario_id TEXT NOT NULL, version INTEGER NOT NULL, document TEXT NOT NULL,
            created_at_ms INTEGER NOT NULL, PRIMARY KEY (scenario_id, version)
        );",
    )
    .map_err(api_error)?;
    Ok(conn)
}

fn parse_presets() -> Result<Vec<StressScenario>, (StatusCode, String)> {
    let presets: Vec<StressScenario> = serde_json::from_str(PRESETS).map_err(api_error)?;
    for preset in &presets {
        validate(preset).map_err(invalid)?;
    }
    Ok(presets)
}

fn seed_presets(conn: &Connection) -> Result<(), (StatusCode, String)> {
    let presets = parse_presets()?;
    let now = now_ms();
    for scenario in presets {
        let doc = serde_json::to_string(&scenario).map_err(api_error)?;
        conn.execute("INSERT OR IGNORE INTO scenarios(id, name, document, builtin, version, updated_at_ms) VALUES (?1, ?2, ?3, 1, 1, ?4)", params![scenario.id, scenario.name, doc, now]).map_err(api_error)?;
        conn.execute("INSERT OR IGNORE INTO scenario_versions(scenario_id, version, document, created_at_ms) VALUES (?1, 1, ?2, ?3)", params![scenario.id, doc, now]).map_err(api_error)?;
    }
    Ok(())
}

pub(crate) fn validate(scenario: &StressScenario) -> Result<(), String> {
    if scenario.id.is_empty()
        || scenario.id.len() > 100
        || !scenario
            .id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Scenario id must contain only letters, numbers, hyphens, or underscores and be at most 100 characters.".into());
    }
    if scenario.name.trim().is_empty() || scenario.name.len() > 120 {
        return Err("Scenario name must contain 1 to 120 characters.".into());
    }
    if scenario
        .description
        .as_ref()
        .is_some_and(|value| value.len() > 2_000)
    {
        return Err("Scenario description must be at most 2,000 characters.".into());
    }
    if scenario.shocks.len() > 10_000 {
        return Err("Scenario may contain at most 10,000 shock rules.".into());
    }
    let mut scopes = BTreeSet::new();
    for shock in &scenario.shocks {
        if !shock.change.is_finite() || shock.change <= -1.0 || shock.change > 10.0 {
            return Err(DomainError::InvalidShock.to_string());
        }
        let key = match &shock.scope {
            ShockScope::Global => "global".to_owned(),
            ShockScope::Category(value) => format!("category:{}", value.to_ascii_lowercase()),
            ShockScope::Venue(value) => format!("venue:{}", value.to_ascii_lowercase()),
            ShockScope::Market(MarketId::Native { coin }) => {
                format!("market:native:{}", coin.to_ascii_uppercase())
            }
            ShockScope::Market(MarketId::Hip3 { dex, coin }) => format!(
                "market:hip3:{}:{}",
                dex.to_ascii_lowercase(),
                coin.to_ascii_uppercase()
            ),
        };
        if !scopes.insert(key) {
            return Err(DomainError::DuplicateShockScope.to_string());
        }
    }
    Ok(())
}

fn record(conn: &Connection, id: &str) -> Result<ScenarioRecord, (StatusCode, String)> {
    let row = conn
        .query_row(
            "SELECT document, builtin, version, updated_at_ms FROM scenarios WHERE id=?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, i64>(2)? as u64,
                    r.get::<_, i64>(3)?,
                ))
            },
        )
        .optional()
        .map_err(api_error)?;
    let Some((document, builtin, version, updated_at_ms)) = row else {
        return Err((StatusCode::NOT_FOUND, "Scenario not found.".into()));
    };
    let scenario = serde_json::from_str(&document).map_err(api_error)?;
    Ok(ScenarioRecord {
        scenario,
        builtin,
        version,
        updated_at_ms,
    })
}

fn record_history(
    conn: &Connection,
    scenario: &StressScenario,
    version: u64,
    at: i64,
) -> Result<(), (StatusCode, String)> {
    let document = serde_json::to_string(scenario).map_err(api_error)?;
    conn.execute("INSERT INTO scenario_versions(scenario_id, version, document, created_at_ms) VALUES (?1, ?2, ?3, ?4)", params![scenario.id, version as i64, document, at]).map_err(api_error)?;
    Ok(())
}

fn persist_updated(
    conn: &Connection,
    scenario: &StressScenario,
    builtin: bool,
) -> Result<ScenarioRecord, (StatusCode, String)> {
    validate(scenario).map_err(invalid)?;
    let tx = conn.unchecked_transaction().map_err(api_error)?;
    let prior = record(&tx, &scenario.id)?;
    let version = prior.version + 1;
    let at = now_ms();
    let document = serde_json::to_string(scenario).map_err(api_error)?;
    tx.execute(
        "UPDATE scenarios SET name=?2, document=?3, version=?4, updated_at_ms=?5 WHERE id=?1",
        params![scenario.id, scenario.name, document, version as i64, at],
    )
    .map_err(api_error)?;
    record_history(&tx, scenario, version, at)?;
    tx.commit().map_err(api_error)?;
    Ok(ScenarioRecord {
        scenario: scenario.clone(),
        builtin,
        version,
        updated_at_ms: at,
    })
}

fn list_records(conn: &Connection) -> Result<Vec<ScenarioRecord>, (StatusCode, String)> {
    let mut statement = conn
        .prepare("SELECT id FROM scenarios ORDER BY builtin DESC, name COLLATE NOCASE, id")
        .map_err(api_error)?;
    let ids = statement
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(api_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(api_error)?;
    let records = ids
        .iter()
        .map(|id| record(conn, id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(records)
}

pub async fn list(
    State(state): State<Arc<crate::AppState>>,
) -> Result<Json<Vec<ScenarioRecord>>, (StatusCode, String)> {
    let conn = open(&state.scenario_db_path)?;
    seed_presets(&conn)?;
    Ok(Json(list_records(&conn)?))
}

pub async fn get(
    Path(id): Path<String>,
    State(state): State<Arc<crate::AppState>>,
) -> Result<Json<ScenarioRecord>, (StatusCode, String)> {
    let conn = open(&state.scenario_db_path)?;
    seed_presets(&conn)?;
    Ok(Json(record(&conn, &id)?))
}

pub async fn create(
    State(state): State<Arc<crate::AppState>>,
    Json(scenario): Json<StressScenario>,
) -> Result<(StatusCode, Json<ScenarioRecord>), (StatusCode, String)> {
    validate(&scenario).map_err(invalid)?;
    let conn = open(&state.scenario_db_path)?;
    seed_presets(&conn)?;
    if conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM scenarios WHERE id=?1)",
            [&scenario.id],
            |r| r.get::<_, bool>(0),
        )
        .map_err(api_error)?
    {
        return Err((StatusCode::CONFLICT, "Scenario id already exists.".into()));
    }
    let at = now_ms();
    let document = serde_json::to_string(&scenario).map_err(api_error)?;
    let tx = conn.unchecked_transaction().map_err(api_error)?;
    tx.execute("INSERT INTO scenarios(id, name, document, builtin, version, updated_at_ms) VALUES (?1, ?2, ?3, 0, 1, ?4)", params![scenario.id, scenario.name, document, at]).map_err(api_error)?;
    record_history(&tx, &scenario, 1, at)?;
    tx.commit().map_err(api_error)?;
    Ok((
        StatusCode::CREATED,
        Json(ScenarioRecord {
            scenario,
            builtin: false,
            version: 1,
            updated_at_ms: at,
        }),
    ))
}

pub async fn update(
    Path(id): Path<String>,
    State(state): State<Arc<crate::AppState>>,
    Json(patch): Json<ScenarioUpdate>,
) -> Result<Json<ScenarioRecord>, (StatusCode, String)> {
    let conn = open(&state.scenario_db_path)?;
    seed_presets(&conn)?;
    let mut scenario = record(&conn, &id)?.scenario;
    if let Some(name) = patch.name {
        scenario.name = name;
    }
    if let Some(description) = patch.description {
        scenario.description = description;
    }
    if let Some(shocks) = patch.shocks {
        scenario.shocks = shocks;
    }
    let builtin = record(&conn, &id)?.builtin;
    Ok(Json(persist_updated(&conn, &scenario, builtin)?))
}

pub async fn rename(
    Path(id): Path<String>,
    State(state): State<Arc<crate::AppState>>,
    Json(body): Json<RenameRequest>,
) -> Result<Json<ScenarioRecord>, (StatusCode, String)> {
    let conn = open(&state.scenario_db_path)?;
    seed_presets(&conn)?;
    let mut scenario = record(&conn, &id)?.scenario;
    scenario.name = body.name;
    let builtin = record(&conn, &id)?.builtin;
    Ok(Json(persist_updated(&conn, &scenario, builtin)?))
}

pub async fn delete(
    Path(id): Path<String>,
    State(state): State<Arc<crate::AppState>>,
) -> Result<StatusCode, (StatusCode, String)> {
    let conn = open(&state.scenario_db_path)?;
    seed_presets(&conn)?;
    let existing = record(&conn, &id)?;
    if existing.builtin {
        return Err((
            StatusCode::FORBIDDEN,
            "Built-in presets cannot be deleted; reset restores their defaults.".into(),
        ));
    }
    let tx = conn.unchecked_transaction().map_err(api_error)?;
    tx.execute("DELETE FROM scenarios WHERE id=?1", [&id])
        .map_err(api_error)?;
    tx.execute("DELETE FROM scenario_versions WHERE scenario_id=?1", [&id])
        .map_err(api_error)?;
    tx.commit().map_err(api_error)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn duplicate(
    Path(id): Path<String>,
    State(state): State<Arc<crate::AppState>>,
    body: Option<Json<DuplicateRequest>>,
) -> Result<(StatusCode, Json<ScenarioRecord>), (StatusCode, String)> {
    let conn = open(&state.scenario_db_path)?;
    seed_presets(&conn)?;
    let mut scenario = record(&conn, &id)?.scenario;
    let sequence = DUPLICATE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let new_id = format!("{}-copy-{}-{sequence}", scenario.id, now_ms());
    scenario.id = new_id;
    if let Some(Json(body)) = body
        && let Some(name) = body.name
    {
        scenario.name = name;
    }
    validate(&scenario).map_err(invalid)?;
    let at = now_ms();
    let document = serde_json::to_string(&scenario).map_err(api_error)?;
    let tx = conn.unchecked_transaction().map_err(api_error)?;
    tx.execute("INSERT INTO scenarios(id, name, document, builtin, version, updated_at_ms) VALUES (?1, ?2, ?3, 0, 1, ?4)", params![scenario.id, scenario.name, document, at]).map_err(api_error)?;
    record_history(&tx, &scenario, 1, at)?;
    tx.commit().map_err(api_error)?;
    Ok((
        StatusCode::CREATED,
        Json(ScenarioRecord {
            scenario,
            builtin: false,
            version: 1,
            updated_at_ms: at,
        }),
    ))
}

pub async fn export(
    Path(id): Path<String>,
    State(state): State<Arc<crate::AppState>>,
) -> Result<Json<StressScenario>, (StatusCode, String)> {
    let conn = open(&state.scenario_db_path)?;
    seed_presets(&conn)?;
    Ok(Json(record(&conn, &id)?.scenario))
}

pub async fn versions(
    Path(id): Path<String>,
    State(state): State<Arc<crate::AppState>>,
) -> Result<Json<Vec<ScenarioVersion>>, (StatusCode, String)> {
    let conn = open(&state.scenario_db_path)?;
    seed_presets(&conn)?;
    let _ = record(&conn, &id)?;
    let mut stmt = conn.prepare("SELECT version, document, created_at_ms FROM scenario_versions WHERE scenario_id=?1 ORDER BY version DESC").map_err(api_error)?;
    let rows = stmt
        .query_map([id], |r| {
            Ok((
                r.get::<_, i64>(0)? as u64,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .map_err(api_error)?;
    rows.map(|row| {
        let (version, document, created_at_ms) = row.map_err(api_error)?;
        let scenario = serde_json::from_str(&document).map_err(api_error)?;
        Ok(ScenarioVersion {
            version,
            created_at_ms,
            scenario,
        })
    })
    .collect::<Result<Vec<_>, _>>()
    .map(Json)
}

pub async fn restore_version(
    Path((id, version)): Path<(String, u64)>,
    State(state): State<Arc<crate::AppState>>,
) -> Result<Json<ScenarioRecord>, (StatusCode, String)> {
    let conn = open(&state.scenario_db_path)?;
    seed_presets(&conn)?;
    let existing = record(&conn, &id)?;
    let document: String = conn
        .query_row(
            "SELECT document FROM scenario_versions WHERE scenario_id=?1 AND version=?2",
            params![id, version as i64],
            |r| r.get(0),
        )
        .optional()
        .map_err(api_error)?
        .ok_or((StatusCode::NOT_FOUND, "Scenario version not found.".into()))?;
    let scenario: StressScenario = serde_json::from_str(&document).map_err(api_error)?;
    Ok(Json(persist_updated(&conn, &scenario, existing.builtin)?))
}

pub async fn reset(
    State(state): State<Arc<crate::AppState>>,
) -> Result<Json<Vec<ScenarioRecord>>, (StatusCode, String)> {
    let conn = open(&state.scenario_db_path)?;
    let tx = conn.unchecked_transaction().map_err(api_error)?;
    for scenario in parse_presets()? {
        let at = now_ms();
        let document = serde_json::to_string(&scenario).map_err(api_error)?;
        tx.execute("INSERT INTO scenarios(id, name, document, builtin, version, updated_at_ms) VALUES (?1, ?2, ?3, 1, 1, ?4) ON CONFLICT(id) DO UPDATE SET name=excluded.name, document=excluded.document, builtin=1, version=1, updated_at_ms=excluded.updated_at_ms", params![scenario.id, scenario.name, document, at]).map_err(api_error)?;
        tx.execute(
            "DELETE FROM scenario_versions WHERE scenario_id=?1",
            [&scenario.id],
        )
        .map_err(api_error)?;
        tx.execute("INSERT INTO scenario_versions(scenario_id, version, document, created_at_ms) VALUES (?1, 1, ?2, ?3)", params![scenario.id, document, at]).map_err(api_error)?;
    }
    tx.commit().map_err(api_error)?;
    Ok(Json(list_records(&conn)?))
}

pub async fn preview(
    Json(request): Json<PreviewRequest>,
) -> Result<Json<Vec<PreviewResult>>, (StatusCode, String)> {
    validate(&request.scenario).map_err(invalid)?;
    if request.markets.len() > 10_000 {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "Preview accepts at most 10,000 markets.".into(),
        ));
    }
    let mut output = Vec::with_capacity(request.markets.len());
    for market in request.markets {
        let model = Market {
            id: market.id.clone(),
            venue: market.venue,
            category: market.category,
            base_asset: None,
            quote_asset: None,
            source_fields: Default::default(),
        };
        let ResolvedShock { change, source } = request
            .scenario
            .resolve_shock(&model)
            .map_err(|error| invalid(error.to_string()))?;
        output.push(PreviewResult {
            market_id: market.id,
            shock: change,
            source,
        });
    }
    Ok(Json(output))
}
