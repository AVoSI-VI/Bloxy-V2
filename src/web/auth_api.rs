//! Login, logout, and the public snapshot of whether the interface is locked.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::session;
use crate::config::{MAX_PASSWORD_BYTES, MIN_PASSWORD_CHARS};
use crate::error::Error;
use crate::state::AppState;

use super::extract::JsonBody;

#[derive(Debug, Serialize)]
pub(super) struct AuthStateResponse {
    auth_required: bool,
    password_set: bool,
    authenticated: bool,
    tls: bool,
}

pub(super) async fn auth_state(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Json<AuthStateResponse> {
    let admin = state.config().admin.clone();
    let credentials = state.auth.credentials();
    Json(AuthStateResponse {
        auth_required: admin.auth_required,
        password_set: credentials.password_hash.is_some(),
        authenticated: session::live_session(&state.auth.sessions, &headers).is_some(),
        tls: admin.tls_enabled,
    })
}

#[derive(Debug, Deserialize)]
pub(super) struct LoginBody {
    password: String,
}

pub(super) async fn login(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    body: Result<JsonBody<LoginBody>, Error>,
) -> Response {
    let JsonBody(body) = match body {
        Ok(body) => body,
        Err(error) => return error.into_response(),
    };
    let ip = addr.ip();
    if state.auth.credentials().password_hash.is_none() {
        return Error::NoPassword.into_response();
    }

    if let Err(error) = state.auth.attempt_password(ip, &body.password).await {
        return error.into_response();
    }

    let token = state.auth.sessions.create();
    let secure = state.config().admin.tls_enabled;
    tracing::info!(%ip, "admin login succeeded");
    (
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, session::set_cookie(&token, secure))],
    )
        .into_response()
}

pub(super) async fn logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(token) = session::live_session(&state.auth.sessions, &headers) {
        state.auth.sessions.remove(&token);
    }
    let secure = state.config().admin.tls_enabled;
    (
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, session::clear_cookie(secure))],
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub(super) struct PasswordBody {
    current: String,
    new: String,
}

pub(super) async fn change_password(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<JsonBody<PasswordBody>, Error>,
) -> Response {
    let JsonBody(body) = match body {
        Ok(body) => body,
        Err(error) => return error.into_response(),
    };
    let ip = addr.ip();
    // Copied before the slow checks so a missing cookie cannot fall through
    // into `clear_except` and drop every session.
    let Some(session_token) = session::live_session(&state.auth.sessions, &headers) else {
        return Error::SessionRequired.into_response();
    };

    if state.auth.credentials().password_hash.is_none() {
        return Error::NoPassword.into_response();
    }

    if let Err(error) = state.auth.attempt_password(ip, &body.current).await {
        tracing::warn!(%ip, "admin password change rejected");
        return error.into_response();
    }

    if body.new.chars().count() < MIN_PASSWORD_CHARS {
        return Error::invalid_input(format!(
            "password must be at least {MIN_PASSWORD_CHARS} characters"
        ))
        .into_response();
    }
    if body.new.len() > MAX_PASSWORD_BYTES {
        return Error::invalid_input(format!(
            "password must be at most {MAX_PASSWORD_BYTES} bytes"
        ))
        .into_response();
    }

    let new_password = body.new;
    let new_hash = match tokio::task::spawn_blocking(move || {
        crate::auth::hash_password(&new_password)
    })
    .await
    {
        Ok(Ok(hash)) => hash,
        Ok(Err(error)) => return Error::from(error).into_response(),
        Err(error) => {
            tracing::error!(%error, "password hashing task failed");
            return Error::internal("password change failed").into_response();
        }
    };

    if let Err(error) = state
        .auth
        .update(|credentials| credentials.password_hash = Some(new_hash))
    {
        return Error::from(error).into_response();
    }
    state.auth.sessions.clear_except(&session_token);
    tracing::info!(%ip, "admin password changed");
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Debug, Serialize)]
pub(super) struct IssuedToken {
    token: String,
}

pub(super) async fn create_token(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<Json<IssuedToken>, Error> {
    let token = state.auth.issue_token()?;
    tracing::info!(ip = %addr.ip(), "admin API token generated");
    Ok(Json(IssuedToken { token }))
}

pub(super) async fn revoke_token(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<StatusCode, Error> {
    state.auth.revoke_token()?;
    tracing::info!(ip = %addr.ip(), "admin API token revoked");
    Ok(StatusCode::NO_CONTENT)
}
