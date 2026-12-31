//! The administration interface: a small JSON API plus the static assets that
//! drive it.

mod api;
mod assets;
mod auth_api;
mod guard;
mod serve;

use std::sync::Arc;

use anyhow::Result;
use axum::extract::State;
use axum::http::header;
use axum::middleware;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::Router;

use crate::state::AppState;

#[cfg(test)]
mod testkit;
#[cfg(test)]
mod tests;

pub async fn serve(state: Arc<AppState>) -> Result<()> {
    let app = router(state.clone());
    serve::run(state, app).await
}

/// Assets, the CA certificate, and login stay outside the gate. `route_layer`
/// (not `layer`) leaves an unknown path as 404 instead of 401.
fn router(state: Arc<AppState>) -> Router {
    let session_only = Router::new()
        .route("/api/auth/logout", post(auth_api::logout))
        .route("/api/auth/password", post(auth_api::change_password))
        .route(
            "/api/auth/token",
            post(auth_api::create_token).delete(auth_api::revoke_token),
        )
        .route_layer(middleware::from_fn(guard::require_session));

    let protected = Router::new()
        .route("/api/status", get(api::status))
        .route("/api/config", get(api::get_config).put(api::put_config))
        .route("/api/reload", post(api::reload))
        .route("/api/lists/refresh", post(api::refresh_lists))
        .route("/api/events", get(api::events).delete(api::clear_events))
        .route("/api/domains", post(api::edit_domain))
        .merge(session_only)
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            guard::require_auth,
        ));

    assets::routes()
        .route("/ca.crt", get(ca_certificate))
        .route("/api/auth/state", get(auth_api::auth_state))
        .route("/api/auth/login", post(auth_api::login))
        .merge(protected)
        .with_state(state)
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
