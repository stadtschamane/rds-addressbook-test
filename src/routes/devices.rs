//! Endpunkte, die der RustDesk-Client im Konto-Modus erwartet.
//!
//! `/api/devices/deploy` und `/api/devices/cli` sind im Pro-Server die
//! Geraete-Registrierung (`rustdesk --deploy --token …`) und die
//! Geraete-Zuordnung (`rustdesk --assign --token …`). Fehlten sie, bekam der
//! Client vom SPA-Fallback HTML statt JSON und brach ab.

use axum::{extract::State, routing::post, Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::middleware::AuthUser;
use crate::error::ApiError;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/devices/deploy", post(deploy))
        .route("/api/devices/cli", post(assign))
}

#[derive(Debug, Deserialize, Default)]
pub struct DeployRequest {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub pk: String,
}

/// Geraet registrieren (Aufruf: `rustdesk --deploy --token <api-token>`).
async fn deploy(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Json(req): Json<DeployRequest>,
) -> Result<Json<Value>, ApiError> {
    if req.id.is_empty() {
        return Err(ApiError::BadRequest("id fehlt".to_string()));
    }

    sqlx::query(
        "INSERT INTO devices (rustdesk_id, last_online)
         VALUES (?, CURRENT_TIMESTAMP)
         ON CONFLICT(rustdesk_id) DO UPDATE SET last_online = CURRENT_TIMESTAMP",
    )
    .bind(&req.id)
    .execute(&state.db)
    .await?;

    tracing::info!(
        "deploy: id={} uuid={} pk_len={} user={}",
        req.id,
        req.uuid,
        req.pk.len(),
        claims.sub
    );

    Ok(Json(json!({ "result": "OK" })))
}

/// Geraet zuordnen (Aufruf: `rustdesk --assign --token … --address_book_name …`).
/// Der Body wird protokolliert; die Zuordnung selbst passiert in der Konsole.
async fn assign(
    AuthUser(claims): AuthUser,
    body: Json<Value>,
) -> Json<Value> {
    tracing::info!("assign von {}: {}", claims.sub, body.0);
    Json(json!({ "result": "OK" }))
}
