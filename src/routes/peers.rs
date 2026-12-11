use axum::http::StatusCode;
use axum::{
    extract::{Path, Query, State},
    routing::{delete, get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::middleware::AuthUser;
use crate::error::ApiError;
use crate::models::peer::*;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/ab/peers", get(get_peers).post(get_peers))
        .route("/api/ab/peer/add/{guid}", post(add_peer))
        .route("/api/ab/peer/update/{guid}", put(update_peer))
        .route("/api/ab/peer/{guid}", delete(delete_peers))
}

#[derive(Debug, Deserialize)]
#[allow(non_snake_case)]
pub struct PeersQuery {
    #[serde(default)]
    pub current: i64,
    #[serde(default = "default_page_size")]
    pub pageSize: i64,
    #[serde(default)]
    pub ab: String,
}

fn default_page_size() -> i64 {
    100
}

/// Verify the user has access to the given address book guid.
/// Returns the guid of the personal AB if `ab` is empty.
pub async fn resolve_ab_guid(
    db: &sqlx::SqlitePool,
    user_id: i64,
    ab_guid: &str,
) -> Result<String, ApiError> {
    if ab_guid.is_empty() {
        // Use personal AB
        let guid: Option<String> = sqlx::query_scalar(
            "SELECT guid FROM address_books WHERE owner_id = ? AND is_personal = TRUE",
        )
        .bind(user_id)
        .fetch_optional(db)
        .await?;
        return guid.ok_or_else(|| ApiError::NotFound("No personal address book found".to_string()));
    }

    // Check ownership or share access
    let has_access: bool = sqlx::query_scalar(
        "SELECT COUNT(*) > 0 FROM address_books ab
         WHERE ab.guid = ? AND (
             ab.owner_id = ?
             OR EXISTS (SELECT 1 FROM ab_shares s WHERE s.ab_guid = ab.guid AND (s.user_id = ? OR s.group_id IN (SELECT group_id FROM user_groups WHERE user_id = ?)))
         )",
    )
    .bind(ab_guid)
    .bind(user_id)
    .bind(user_id)
    .bind(user_id)
    .fetch_one(db)
    .await?;

    if !has_access {
        return Err(ApiError::Forbidden("Access denied to this address book".to_string()));
    }

    Ok(ab_guid.to_string())
}

async fn get_peers(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Query(query): Query<PeersQuery>,
) -> Result<Json<PeersResponse>, ApiError> {
    let guid = resolve_ab_guid(&state.db, claims.user_id, &query.ab).await?;

    let offset = if query.current > 0 {
        (query.current - 1) * query.pageSize
    } else {
        0
    };

    let peers = sqlx::query_as::<_, Peer>(
        "SELECT * FROM peers WHERE ab_guid = ? ORDER BY rustdesk_id LIMIT ? OFFSET ?",
    )
    .bind(&guid)
    .bind(query.pageSize)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;

    let total: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM peers WHERE ab_guid = ?")
            .bind(&guid)
            .fetch_one(&state.db)
            .await?;

    let mut payloads = Vec::new();
    for peer in &peers {
        let tags: Vec<String> = sqlx::query_scalar(
            "SELECT t.name FROM tags t JOIN peer_tags pt ON t.id = pt.tag_id WHERE pt.peer_id = ?",
        )
        .bind(peer.id)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        payloads.push(PeerPayload {
            id: peer.rustdesk_id.clone(),
            hash: peer.hash.clone(),
            username: peer.username.clone(),
            hostname: peer.hostname.clone(),
            platform: peer.platform.clone(),
            alias: peer.alias.clone(),
            tags,
            note: peer.note.clone(),
            password: peer.password.clone(),
        });
    }

    Ok(Json(PeersResponse {
        data: payloads,
        total,
    }))
}

async fn add_peer(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(guid): Path<String>,
    Json(req): Json<AddPeerRequest>,
) -> Result<StatusCode, ApiError> {
    let guid = resolve_ab_guid(&state.db, claims.user_id, &guid).await?;

    sqlx::query(
        "INSERT INTO peers (ab_guid, rustdesk_id, hash, username, hostname, platform, alias, note, password)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(ab_guid, rustdesk_id) DO UPDATE SET
             hash = excluded.hash,
             username = excluded.username,
             hostname = excluded.hostname,
             platform = excluded.platform,
             alias = excluded.alias,
             note = excluded.note,
             -- 2026-12-11: ein Push ohne Passwort darf ein gesetztes Passwort nicht loeschen
             password = CASE WHEN excluded.password != '' THEN excluded.password ELSE peers.password END,
             updated_at = CURRENT_TIMESTAMP",
    )
    .bind(&guid)
    .bind(&req.id)
    .bind(&req.hash)
    .bind(&req.username)
    .bind(&req.hostname)
    .bind(&req.platform)
    .bind(&req.alias)
    .bind(&req.note)
    .bind(&req.password)
    .execute(&state.db)
    .await?;

    // Update tags if provided
    if !req.tags.is_empty() {
        // Get the actual peer id (might differ if it was an update)
        let actual_peer_id: i64 = sqlx::query_scalar(
            "SELECT id FROM peers WHERE ab_guid = ? AND rustdesk_id = ?",
        )
        .bind(&guid)
        .bind(&req.id)
        .fetch_one(&state.db)
        .await?;

        sqlx::query("DELETE FROM peer_tags WHERE peer_id = ?")
            .bind(actual_peer_id)
            .execute(&state.db)
            .await?;

        for tag_name in &req.tags {
            let tag_id: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM tags WHERE ab_guid = ? AND name = ?",
            )
            .bind(&guid)
            .bind(tag_name)
            .fetch_optional(&state.db)
            .await?;

            if let Some(tag_id) = tag_id {
                sqlx::query("INSERT OR IGNORE INTO peer_tags (peer_id, tag_id) VALUES (?, ?)")
                    .bind(actual_peer_id)
                    .bind(tag_id)
                    .execute(&state.db)
                    .await?;
            }
        }
    }

    Ok(StatusCode::OK)
}

async fn update_peer(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(guid): Path<String>,
    Json(req): Json<UpdatePeerRequest>,
) -> Result<StatusCode, ApiError> {
    let guid = resolve_ab_guid(&state.db, claims.user_id, &guid).await?;
    if req.id.is_empty() {
        return Err(ApiError::BadRequest("id is required".to_string()));
    }

    // 2026-12-11: Passwort/Hash darf nur der Eigentuemer setzen. Ein Nutzer mit
    // Lese-Freigabe (Schulungskonto) soll keine Geraetepasswoerter aendern.
    if req.password.is_some() || req.hash.is_some() {
        let owner: Option<i64> =
            sqlx::query_scalar("SELECT owner_id FROM address_books WHERE guid = ?")
                .bind(&guid)
                .fetch_optional(&state.db)
                .await?;
        if owner != Some(claims.user_id) {
            return Err(ApiError::Forbidden(
                "Only the address book owner may set peer passwords".to_string(),
            ));
        }
    }

    // Nur die mitgeschickten Felder aktualisieren.
    let mut sets: Vec<&str> = Vec::new();
    if req.hash.is_some() {
        sets.push("hash = ?");
    }
    if req.password.is_some() {
        sets.push("password = ?");
    }
    if req.username.is_some() {
        sets.push("username = ?");
    }
    if req.hostname.is_some() {
        sets.push("hostname = ?");
    }
    if req.platform.is_some() {
        sets.push("platform = ?");
    }
    if req.alias.is_some() {
        sets.push("alias = ?");
    }
    if req.note.is_some() {
        sets.push("note = ?");
    }
    if sets.is_empty() && req.tags.is_none() {
        return Ok(StatusCode::OK);
    }
    if !sets.is_empty() {
        sets.push("updated_at = CURRENT_TIMESTAMP");
    }

    if !sets.is_empty() {
        let sql = format!(
            "UPDATE peers SET {} WHERE ab_guid = ? AND rustdesk_id = ?",
            sets.join(", ")
        );
        let mut q = sqlx::query(&sql);
        if let Some(v) = req.hash.clone() {
            q = q.bind(v);
        }
        if let Some(v) = req.password.clone() {
            q = q.bind(v);
        }
        if let Some(v) = req.username.clone() {
            q = q.bind(v);
        }
        if let Some(v) = req.hostname.clone() {
            q = q.bind(v);
        }
        if let Some(v) = req.platform.clone() {
            q = q.bind(v);
        }
        if let Some(v) = req.alias.clone() {
            q = q.bind(v);
        }
        if let Some(v) = req.note.clone() {
            q = q.bind(v);
        }
        q.bind(&guid).bind(&req.id).execute(&state.db).await?;
    }

    // 2026-12-11: Tags separat setzen — der Client schickt {"id":..,"tags":[..]}
    // (Ab.changeTagForPeers). Ohne das bliebe die Zuordnung still aus.
    if let Some(tags) = req.tags.clone() {
        let peer_id: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM peers WHERE ab_guid = ? AND rustdesk_id = ?",
        )
        .bind(&guid)
        .bind(&req.id)
        .fetch_optional(&state.db)
        .await?;
        if let Some(pid) = peer_id {
            sqlx::query("DELETE FROM peer_tags WHERE peer_id = ?")
                .bind(pid)
                .execute(&state.db)
                .await?;
            for tag_name in &tags {
                let tag_name = tag_name.as_str().unwrap_or_default();
                if tag_name.is_empty() {
                    continue;
                }
                let tag_id: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM tags WHERE ab_guid = ? AND name = ?",
                )
                .bind(&guid)
                .bind(tag_name)
                .fetch_optional(&state.db)
                .await?;
                if let Some(tid) = tag_id {
                    sqlx::query("INSERT OR IGNORE INTO peer_tags (peer_id, tag_id) VALUES (?, ?)")
                        .bind(pid)
                        .bind(tid)
                        .execute(&state.db)
                        .await?;
                }
            }
        }
    }

    Ok(StatusCode::OK)
}

async fn delete_peers(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(guid): Path<String>,
    Json(body): Json<Value>,
) -> Result<StatusCode, ApiError> {
    let guid = resolve_ab_guid(&state.db, claims.user_id, &guid).await?;

    // 2026-12-11: Der Client sendet beim Loeschen ein NACKTES ARRAY von IDs
    // (`jsonEncode(ids)` in Ab.deletePeers). Die Objektform {ids:[],id:..}
    // bleibt als Altform erlaubt; unbekannte Formen lehnen wir nicht ab,
    // sondern loeschen nichts.
    let mut ids_to_delete: Vec<String> = Vec::new();
    match &body {
        Value::Array(items) => {
            for item in items {
                if let Some(s) = item.as_str() {
                    ids_to_delete.push(s.to_string());
                }
            }
        }
        Value::Object(map) => {
            if let Some(arr) = map.get("ids").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        ids_to_delete.push(s.to_string());
                    }
                }
            }
            if let Some(s) = map.get("id").and_then(|v| v.as_str()) {
                ids_to_delete.push(s.to_string());
            }
        }
        _ => {}
    }

    for rustdesk_id in &ids_to_delete {
        // Delete peer_tags first
        sqlx::query(
            "DELETE FROM peer_tags WHERE peer_id IN (SELECT id FROM peers WHERE ab_guid = ? AND rustdesk_id = ?)",
        )
        .bind(&guid)
        .bind(rustdesk_id)
        .execute(&state.db)
        .await?;

        sqlx::query("DELETE FROM peers WHERE ab_guid = ? AND rustdesk_id = ?")
            .bind(&guid)
            .bind(rustdesk_id)
            .execute(&state.db)
            .await?;
    }

    Ok(StatusCode::OK)
}
