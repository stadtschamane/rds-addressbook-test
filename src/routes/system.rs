use axum::{extract::{Query, State}, routing::{get, post}, Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::middleware::AuthUser;
use crate::error::ApiError;
use crate::models::device::*;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/heartbeat", post(heartbeat))
        .route("/api/system/heartbeat", post(heartbeat))
        .route("/api/system/sysinfo", post(sysinfo))
        .route("/api/sysinfo", post(sysinfo))
        .route("/api/audit", post(audit))
        // 2026-12-11: Der Client ruft diese beiden Endpunkte im Konto-Modus auf.
        // Fehlten sie, antwortete der SPA-Fallback mit HTML und der Client
        // landete in einem Fehlerzustand.
        .route(
            "/api/device-group/accessible",
            get(device_group_accessible).post(device_group_accessible),
        )
        .route(
            "/api/login-options",
            get(login_options).post(login_options),
        )
        // 2026-12-11: Der Gruppen-Tab des Clients listet Geraete ueber /api/peers
        // (GET mit current/pageSize/accessible/status). Fehlte die Route,
        // meldete der Client "Aktualisierung der Gruppe fehlgeschlagen: not found".
        .route("/api/peers", get(list_peers))
}

/// Sichtbare Geraetegruppen (Pro-Feature). Leere Liste ist eine gueltige Antwort.
async fn device_group_accessible(AuthUser(_claims): AuthUser) -> Json<Value> {
    Json(json!({ "data": [], "total": 0 }))
}

/// Anmeldeoptionen. Wir kennen nur Benutzername/Passwort.
/// 2026-12-11: Der Client liest diese Antwort als NACKTES ARRAY von Strings
/// (`UserModel.queryOidcLoginOptions`: `for (final item in jsonDecode(body))`
/// und `item as String`). Eine Huelle {"data":{...}} wirft
/// "type '_Map<String, dynamic>' is not a subtype of type 'Iterable<dynamic>'"
/// und laesst den Anmeldedialog fehlschlagen.
async fn login_options() -> Json<Value> {
    Json(json!([]))
}

async fn heartbeat(
    State(state): State<AppState>,
    Json(req): Json<HeartbeatRequest>,
) -> Result<Json<Value>, ApiError> {
    if !req.id.is_empty() {
        sqlx::query(
            "INSERT INTO devices (rustdesk_id, last_online)
             VALUES (?, CURRENT_TIMESTAMP)
             ON CONFLICT(rustdesk_id) DO UPDATE SET last_online = CURRENT_TIMESTAMP",
        )
        .bind(&req.id)
        .execute(&state.db)
        .await?;
    }

    // The client expects a modified_at field back
    Ok(Json(json!({ "modified_at": "" })))
}

async fn sysinfo(
    State(state): State<AppState>,
    Json(req): Json<SysinfoRequest>,
) -> Result<Json<Value>, ApiError> {
    if !req.id.is_empty() {
        sqlx::query(
            "INSERT INTO devices (rustdesk_id, hostname, platform, os, cpu, memory, version, last_online)
             VALUES (?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
             ON CONFLICT(rustdesk_id) DO UPDATE SET
                 hostname = excluded.hostname,
                 platform = excluded.platform,
                 os = excluded.os,
                 cpu = excluded.cpu,
                 memory = excluded.memory,
                 version = excluded.version,
                 last_online = CURRENT_TIMESTAMP",
        )
        .bind(&req.id)
        .bind(&req.hostname)
        .bind(&req.platform)
        .bind(&req.os)
        .bind(&req.cpu)
        .bind(&req.memory)
        .bind(&req.version)
        .execute(&state.db)
        .await?;
    }

    Ok(Json(json!({})))
}

async fn audit(
    State(state): State<AppState>,
    Json(req): Json<AuditRequest>,
) -> Result<Json<Value>, ApiError> {
    let rustdesk_id = if req.rustdesk_id.is_empty() {
        &req.id
    } else {
        &req.rustdesk_id
    };

    sqlx::query(
        "INSERT INTO audit_log (action, rustdesk_id, peer_id, ip, note) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&req.action)
    .bind(rustdesk_id)
    .bind(&req.peer_id)
    .bind(&req.ip)
    .bind(&req.note)
    .execute(&state.db)
    .await?;

    Ok(Json(json!({})))
}

/// GET /api/peers — Geraeteliste fuer den Gruppen-Tab des Clients.
///
/// 2026-12-11: Der Client ruft sie im Konto-Modus ab
/// (`GroupModel._getPeers`: current/pageSize/accessible/status). Erwartet wird
/// `{data:[{id,info:{username,os,device_name},status,user,user_name,
/// device_group_name,note}],total:N}`. Sichtbarkeit: Admin sieht alle Geraete,
/// alle anderen nur Geraete, die in einem fuer sie lesbaren Adressbuch stehen.
#[derive(Debug, Deserialize)]
struct PeersListQuery {
    #[serde(default)]
    current: i64,
    #[serde(default)]
    pageSize: i64,
    #[serde(default)]
    status: String,
    #[serde(default)]
    accessible: String,
}

async fn list_peers(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Query(q): Query<PeersListQuery>,
) -> Result<Json<Value>, ApiError> {
    let page_size = if q.pageSize > 0 { q.pageSize.min(500) } else { 100 };
    let offset = if q.current > 0 { (q.current - 1) * page_size } else { 0 };

    let rows: Vec<(String, String, String, String, String, String, i64)> = if claims.is_admin {
        sqlx::query_as(
            "SELECT d.rustdesk_id, COALESCE(d.hostname,''), COALESCE(d.platform,''),
                    COALESCE(d.os,''), COALESCE(d.version,''), COALESCE(d.last_online,''),
                    CASE WHEN d.last_online IS NOT NULL
                              AND (strftime('%s','now') - strftime('%s', d.last_online)) < 180
                         THEN 1 ELSE 0 END
             FROM devices d ORDER BY d.rustdesk_id",
        )
        .fetch_all(&state.db)
        .await?
    } else {
        sqlx::query_as(
            "SELECT DISTINCT d.rustdesk_id, COALESCE(d.hostname,''), COALESCE(d.platform,''),
                    COALESCE(d.os,''), COALESCE(d.version,''), COALESCE(d.last_online,''),
                    CASE WHEN d.last_online IS NOT NULL
                              AND (strftime('%s','now') - strftime('%s', d.last_online)) < 180
                         THEN 1 ELSE 0 END
             FROM devices d
             JOIN peers p ON p.rustdesk_id = d.rustdesk_id
             JOIN address_books ab ON ab.guid = p.ab_guid
             WHERE ab.owner_id = ?
                OR EXISTS (SELECT 1 FROM ab_shares s
                           WHERE s.ab_guid = ab.guid
                             AND (s.user_id = ?
                                  OR s.group_id IN (SELECT group_id FROM user_groups WHERE user_id = ?)))
             ORDER BY d.rustdesk_id",
        )
        .bind(claims.user_id)
        .bind(claims.user_id)
        .bind(claims.user_id)
        .fetch_all(&state.db)
        .await?
    };

    let only_online = q.status == "1";
    let mut items: Vec<Value> = Vec::new();
    for (id, hostname, platform, os, version, last_online, online) in rows {
        if only_online && online == 0 {
            continue;
        }
        items.push(json!({
            "id": id,
            "info": {
                "username": "",
                "os": os,
                "device_name": hostname,
                "platform": platform,
                "version": version,
                "last_online": last_online,
            },
            "status": online,
            "user": "",
            "user_name": "",
            "device_group_name": null,
            "note": ""
        }));
    }

    let total = items.len() as i64;
    let _ = &q.accessible;
    let page: Vec<Value> = items
        .into_iter()
        .skip(offset.max(0) as usize)
        .take(page_size as usize)
        .collect();
    Ok(Json(json!({ "data": page, "total": total })))
}
