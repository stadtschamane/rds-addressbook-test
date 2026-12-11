use axum::{
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "web/dist/"]
struct FrontendAssets;

pub async fn serve_frontend(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');

    // Try to serve the exact file
    if let Some(file) = FrontendAssets::get(path) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, mime.as_ref())],
            file.data.into_owned(),
        )
            .into_response()
    } else {
        // 2026-12-11: Unbekannte API-Pfade bekommen JSON statt der SPA.
        // Vorher antwortete der Fallback mit HTML und 200; der Client parste
        // das als JSON und meldete "Unexpected end of input".
        if path.starts_with("api/") {
            return (
                StatusCode::NOT_FOUND,
                [(header::CONTENT_TYPE, "application/json")],
                r#"{"error":"not found"}"#,
            )
                .into_response();
        }
        // SPA fallback: serve index.html for any non-file route
        match FrontendAssets::get("index.html") {
            Some(file) => Html(String::from_utf8_lossy(&file.data).to_string()).into_response(),
            None => (StatusCode::NOT_FOUND, "Frontend not built").into_response(),
        }
    }
}
