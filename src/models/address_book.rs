use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AddressBook {
    pub guid: String,
    pub name: String,
    pub owner_id: i64,
    pub is_personal: bool,
    pub created_at: String,
}

/// Response for GET /api/ab/personal — matches RustDesk client expectation.
///
/// 2026-12-11: Der Client (1.5.5, `_getPersonalAbGuid`) liest `json['guid']`
/// auf OBERSTER Ebene. Fehlt das Feld, setzt er `_personalAbGuid = null` und
/// schaltet in den Legacy-Modus: er ruft dann nur `/api/ab` ab, ignoriert
/// geteilte Adressbuecher UND verwirft das Passwortfeld
/// (`p.remove('password'); // legacy ab ignore password`).
/// `guid` steht deshalb zusaetzlich zu `data` oben.
#[derive(Debug, Serialize)]
pub struct AbPersonalResponse {
    pub guid: String,
    pub data: AbProfile,
}

#[derive(Debug, Serialize)]
pub struct AbProfile {
    pub guid: String,
    pub name: String,
    pub owner: String,
    pub rule: i32,
    pub note: String,
}

/// Response for GET /api/ab/shared/profiles.
#[derive(Debug, Serialize)]
pub struct AbSharedProfilesResponse {
    pub data: Vec<AbProfile>,
    pub total: i64,
}

/// Legacy address book format (GET /api/ab).
/// The `data` field is a JSON *string* containing serialized peers/tags.
#[derive(Debug, Serialize)]
pub struct LegacyAbResponse {
    pub data: String,
}

/// The inner content of the legacy address book data string.
#[derive(Debug, Serialize, Deserialize)]
pub struct LegacyAbData {
    pub tags: Vec<String>,
    pub peers: Vec<LegacyPeer>,
    pub tag_colors: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LegacyPeer {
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
}

/// Legacy POST /api/ab request body.
#[derive(Debug, Deserialize)]
pub struct LegacyAbUpdateRequest {
    pub data: String,
}
