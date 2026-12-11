use axum::http::StatusCode;
use axum::{
    extract::{Path, State},
    routing::{delete, get, post, put},
    Json, Router,
};
use serde_json::{json, Value};

use crate::auth::middleware::AuthUser;
use crate::error::ApiError;
use crate::models::tag::*;
use crate::routes::peers::resolve_ab_guid;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/ab/tags/{guid}", get(get_tags).post(get_tags))
        .route("/api/ab/tag/add/{guid}", post(add_tag))
        .route("/api/ab/tag/rename/{guid}", put(rename_tag))
        .route("/api/ab/tag/update/{guid}", put(update_tag_color))
        .route("/api/ab/tag/{guid}", delete(delete_tags))
}

async fn get_tags(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(guid): Path<String>,
) -> Result<Json<Vec<TagPayload>>, ApiError> {
    let guid = resolve_ab_guid(&state.db, claims.user_id, &guid).await?;

    let tags = sqlx::query_as::<_, Tag>(
        "SELECT * FROM tags WHERE ab_guid = ? ORDER BY name",
    )
    .bind(&guid)
    .fetch_all(&state.db)
    .await?;

    let data: Vec<TagPayload> = tags
        .into_iter()
        .map(|t| TagPayload {
            name: t.name,
            color: t.color,
        })
        .collect();

    // 2026-12-11: Der Client liest diese Antwort als NACKTES ARRAY
    // (`_fetchTags` -> `_jsonDecodeRespList`, `for (final d in json)`).
    // Eine Huelle {"data":..,"total":..} fuehrt zu
    // "Aktualisierung des Adressbuchs fehlgeschlagen: 'data':[...]".
    Ok(Json(data))
}

async fn add_tag(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(guid): Path<String>,
    Json(req): Json<AddTagRequest>,
) -> Result<StatusCode, ApiError> {
    let guid = resolve_ab_guid(&state.db, claims.user_id, &guid).await?;

    sqlx::query("INSERT OR IGNORE INTO tags (ab_guid, name, color) VALUES (?, ?, ?)")
        .bind(&guid)
        .bind(&req.name)
        .bind(req.color)
        .execute(&state.db)
        .await?;

    Ok(StatusCode::OK)
}

async fn rename_tag(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(guid): Path<String>,
    Json(req): Json<RenameTagRequest>,
) -> Result<StatusCode, ApiError> {
    let guid = resolve_ab_guid(&state.db, claims.user_id, &guid).await?;

    sqlx::query("UPDATE tags SET name = ? WHERE ab_guid = ? AND name = ?")
        .bind(&req.new)
        .bind(&guid)
        .bind(&req.old)
        .execute(&state.db)
        .await?;

    Ok(StatusCode::OK)
}

async fn update_tag_color(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(guid): Path<String>,
    Json(req): Json<UpdateTagColorRequest>,
) -> Result<StatusCode, ApiError> {
    let guid = resolve_ab_guid(&state.db, claims.user_id, &guid).await?;

    sqlx::query("UPDATE tags SET color = ? WHERE ab_guid = ? AND name = ?")
        .bind(req.color)
        .bind(&guid)
        .bind(&req.name)
        .execute(&state.db)
        .await?;

    Ok(StatusCode::OK)
}

async fn delete_tags(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(guid): Path<String>,
    Json(body): Json<Value>,
) -> Result<StatusCode, ApiError> {
    let guid = resolve_ab_guid(&state.db, claims.user_id, &guid).await?;

    // 2026-12-11: Der Client sendet beim Loeschen ein NACKTES ARRAY von Tag-Namen
    // (`jsonEncode([tag])` in Ab.deleteTag). Objektform {names:[],name:..}
    // bleibt als Altform erlaubt.
    let mut names: Vec<String> = Vec::new();
    match &body {
        Value::Array(items) => {
            for item in items {
                if let Some(s) = item.as_str() {
                    names.push(s.to_string());
                }
            }
        }
        Value::Object(map) => {
            if let Some(arr) = map.get("names").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        names.push(s.to_string());
                    }
                }
            }
            if let Some(s) = map.get("name").and_then(|v| v.as_str()) {
                names.push(s.to_string());
            }
        }
        _ => {}
    }

    for name in &names {
        // Remove peer_tags associations first
        sqlx::query(
            "DELETE FROM peer_tags WHERE tag_id IN (SELECT id FROM tags WHERE ab_guid = ? AND name = ?)",
        )
        .bind(&guid)
        .bind(name)
        .execute(&state.db)
        .await?;

        sqlx::query("DELETE FROM tags WHERE ab_guid = ? AND name = ?")
            .bind(&guid)
            .bind(name)
            .execute(&state.db)
            .await?;
    }

    Ok(StatusCode::OK)
}
