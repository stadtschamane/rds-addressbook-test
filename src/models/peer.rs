use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Peer {
    pub id: i64,
    pub ab_guid: String,
    pub rustdesk_id: String,
    pub hash: String,
    pub username: String,
    pub hostname: String,
    pub platform: String,
    pub alias: String,
    pub note: String,
    // 2026-12-11: Geraetepasswort fuer den 1-Klick aus dem geteilten Adressbuch.
    pub password: String,
    pub created_at: String,
    pub updated_at: String,
}

/// Peer as returned to the RustDesk client.
#[derive(Debug, Serialize)]
pub struct PeerPayload {
    pub id: String,
    pub hash: String,
    pub username: String,
    pub hostname: String,
    pub platform: String,
    pub alias: String,
    pub tags: Vec<String>,
    pub note: String,
    // 2026-12-11: Der Client nutzt dieses Feld bei einem geteilten Adressbuch
    // als Sitzungspasswort (isSharedPassword) — kein Passwortdialog mehr.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub password: String,
}

/// Request to add a peer.
#[derive(Debug, Deserialize)]
pub struct AddPeerRequest {
    pub id: String,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: String,
    // 2026-12-11: optional beim Anlegen mitgeben (Client: addIdToCurrent()).
    #[serde(default)]
    pub password: String,
}

/// Request to update a peer.
#[derive(Debug, Deserialize)]
pub struct UpdatePeerRequest {
    /// RustDesk-ID des Eintrags (Client sendet sie immer mit).
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub hash: Option<String>,
    // 2026-12-11: geteiltes Adressbuch-Passwort setzen/aendern.
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub hostname: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub note: Option<String>,
}

/// Response for GET /api/ab/peers.
#[derive(Debug, Serialize)]
pub struct PeersResponse {
    pub data: Vec<PeerPayload>,
    pub total: i64,
}

/// Request to delete peers (can be batch).
#[derive(Debug, Deserialize)]
pub struct DeletePeersRequest {
    #[serde(default)]
    pub ids: Vec<String>,
    /// Single ID variant (some client versions send this).
    #[serde(default)]
    pub id: Option<String>,
}
