//! Login, logout, and the public snapshot of whether the interface is locked.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::{hash_password, new_api_token, session, verify_password, MIN_PASSWORD_CHARS};
use crate::error::Error;
use crate::state::AppState;

use super::extract::JsonBody;
use super::guard;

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
        authenticated: authenticated(&state, &headers),
        tls: admin.tls_enabled,
    })
}

fn authenticated(state: &AppState, headers: &HeaderMap) -> bool {
    if session::cookie_value(headers).is_some_and(|token| state.auth.sessions.touch(token)) {
        return true;
    }
    guard::bearer_token(headers).is_some_and(|token| state.auth.credentials().accepts_token(token))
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
    if let Err(retry_after) = state.auth.lockout.check(ip) {
        tracing::warn!(%ip, "admin login locked out");
        return guard::locked_out(retry_after);
    }

    let Some(hash) = state.auth.credentials().password_hash else {
        return Error::NoPassword.into_response();
    };

    let password = body.password;
    let accepted =
        match tokio::task::spawn_blocking(move || verify_password(&hash, &password)).await {
            Ok(accepted) => accepted,
            Err(error) => {
                tracing::error!(%error, "password verification task failed");
                false
            }
        };

    if !accepted {
        state.auth.lockout.record_failure(ip);
        tracing::warn!(%ip, "admin login failed");
        return guard::invalid_credentials(state.auth.login_failure_delay).await;
    }

    state.auth.lockout.clear(ip);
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
    if let Some(token) = session::cookie_value(&headers) {
        state.auth.sessions.remove(token);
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
    let Some(session_token) = session::cookie_value(&headers).map(str::to_owned) else {
        return Error::SessionRequired.into_response();
    };

    if let Err(retry_after) = state.auth.lockout.check(ip) {
        tracing::warn!(%ip, "admin password change locked out");
        return guard::locked_out(retry_after);
    }

    let Some(hash) = state.auth.credentials().password_hash else {
        return Error::NoPassword.into_response();
    };

    let current = body.current;
    let accepted = match tokio::task::spawn_blocking(move || verify_password(&hash, &current)).await
    {
        Ok(accepted) => accepted,
        Err(error) => {
            tracing::error!(%error, "password verification task failed");
            false
        }
    };
    if !accepted {
        state.auth.lockout.record_failure(ip);
        tracing::warn!(%ip, "admin password change rejected");
        return guard::invalid_credentials(state.auth.login_failure_delay).await;
    }

    if body.new.chars().count() < MIN_PASSWORD_CHARS {
        return Error::invalid_input(format!(
            "password must be at least {MIN_PASSWORD_CHARS} characters"
        ))
        .into_response();
    }

    let new_password = body.new;
    let new_hash = match tokio::task::spawn_blocking(move || hash_password(&new_password)).await {
        Ok(Ok(hash)) => hash,
        Ok(Err(error)) => return Error::from(error).into_response(),
        Err(error) => {
            tracing::error!(%error, "password hashing task failed");
            return Error::internal("password change failed").into_response();
        }
    };

    let mut credentials = state.auth.credentials();
    credentials.password_hash = Some(new_hash);
    if let Err(error) = state.auth.set_credentials(credentials) {
        return Error::from(error).into_response();
    }
    state.auth.sessions.clear_except(&session_token);
    state.auth.lockout.clear(ip);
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
    let (token, hash) = new_api_token();
    let mut credentials = state.auth.credentials();
    credentials.api_token_hash = Some(hash);
    state.auth.set_credentials(credentials)?;
    tracing::info!(ip = %addr.ip(), "admin API token generated");
    Ok(Json(IssuedToken { token }))
}

pub(super) async fn revoke_token(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<StatusCode, Error> {
    let mut credentials = state.auth.credentials();
    credentials.api_token_hash = None;
    state.auth.set_credentials(credentials)?;
    tracing::info!(ip = %addr.ip(), "admin API token revoked");
    Ok(StatusCode::NO_CONTENT)
}
