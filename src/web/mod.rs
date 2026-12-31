//! The administration interface: a small JSON API plus the static assets that
//! drive it.

mod api;
mod assets;
mod auth_api;
mod extract;
mod guard;
mod headers;
mod serve;

use std::sync::Arc;

use anyhow::Result;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::header;
use axum::middleware;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::Router;

use crate::config::{API_BODY_LIMIT, AUTH_BODY_LIMIT};
use crate::error::Error;
use crate::state::AppState;

#[cfg(test)]
mod testkit;
#[cfg(test)]
mod tests;

/// Method, path, and auth class for every JSON route. Tests compare this set
/// with the rows of `docs/api.md`.
#[cfg(test)]
pub(crate) const ROUTES: &[(&str, &str, &str)] = &[
    ("GET", "/api/v1/healthz", "none"),
    ("GET", "/api/v1/auth/state", "none"),
    ("POST", "/api/v1/auth/login", "none"),
    ("POST", "/api/v1/auth/logout", "session"),
    ("POST", "/api/v1/auth/password", "session"),
    ("POST", "/api/v1/auth/token", "session"),
    ("DELETE", "/api/v1/auth/token", "session"),
    ("GET", "/api/v1/status", "session or token"),
    ("GET", "/api/v1/config", "session or token"),
    ("PUT", "/api/v1/config", "session or token"),
    ("POST", "/api/v1/reload", "session or token"),
    ("POST", "/api/v1/lists/refresh", "session or token"),
    ("GET", "/api/v1/events", "session or token"),
    ("DELETE", "/api/v1/events", "session or token"),
    ("POST", "/api/v1/domains", "session or token"),
];

pub async fn serve(state: Arc<AppState>) -> Result<()> {
    let app = router(state.clone());
    serve::run(state, app).await
}

/// Assets, the CA certificate, and login stay outside the gate. `route_layer`
/// (not `layer`) leaves an unknown path as 404 instead of 401.
fn router(state: Arc<AppState>) -> Router {
    let session_only = Router::new()
        .route("/api/v1/auth/logout", post(auth_api::logout))
        .route("/api/v1/auth/password", post(auth_api::change_password))
        .route(
            "/api/v1/auth/token",
            post(auth_api::create_token).delete(auth_api::revoke_token),
        )
        .route_layer(middleware::from_fn(guard::require_session))
        .layer(DefaultBodyLimit::max(AUTH_BODY_LIMIT));

    let protected = Router::new()
        .route("/api/v1/status", get(api::status))
        .route("/api/v1/config", get(api::get_config).put(api::put_config))
        .route("/api/v1/reload", post(api::reload))
        .route("/api/v1/lists/refresh", post(api::refresh_lists))
        .route("/api/v1/events", get(api::events).delete(api::clear_events))
        .route("/api/v1/domains", post(api::edit_domain))
        .merge(session_only)
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            guard::require_auth,
        ));

    let public_auth = Router::new()
        .route("/api/v1/auth/state", get(auth_api::auth_state))
        .route("/api/v1/auth/login", post(auth_api::login))
        .layer(DefaultBodyLimit::max(AUTH_BODY_LIMIT));

    assets::routes()
        .route("/ca.crt", get(ca_certificate))
        .route("/api/v1/healthz", get(api::healthz))
        .merge(public_auth)
        .merge(protected)
        .fallback(api_fallback)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(DefaultBodyLimit::max(API_BODY_LIMIT))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            headers::apply,
        ))
        .with_state(state)
}

async fn api_fallback(request: axum::extract::Request) -> impl IntoResponse {
    if request.uri().path().starts_with("/api/") {
        Error::NotFound.into_response()
    } else {
        axum::http::StatusCode::NOT_FOUND.into_response()
    }
}

async fn method_not_allowed() -> impl IntoResponse {
    Error::MethodNotAllowed
}

async fn ca_certificate(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/x-x509-ca-cert"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"bloxy-ca.crt\"",
            ),
        ],
        state.ca.ca_pem().to_string(),
    )
}
