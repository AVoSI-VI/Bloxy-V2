//! One admin-API error type, rendered as `{"error":{"code","message"}}`.

use std::time::Duration;

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

/// Largest admin JSON body accepted on non-auth routes.
pub const API_BODY_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{message}")]
    InvalidInput { message: String },
    #[error("authentication required")]
    AuthRequired,
    #[error("invalid credentials")]
    AuthInvalid,
    #[error("this endpoint requires a session")]
    SessionRequired,
    #[error("no admin password is set")]
    NoPassword,
    #[error("not found")]
    NotFound,
    #[error("method not allowed")]
    MethodNotAllowed,
    #[error("too many attempts; try again in {retry_after_secs} seconds")]
    RateLimited { retry_after_secs: u64 },
    #[error("{message}")]
    Internal { message: String },
    #[error("request body is too large")]
    TooLarge,
}

impl Error {
    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::InvalidInput {
            message: message.into(),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal {
            message: message.into(),
        }
    }

    pub fn rate_limited(retry_after: Duration) -> Self {
        Self::RateLimited {
            retry_after_secs: retry_after.as_secs().max(1),
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::InvalidInput { .. } => StatusCode::BAD_REQUEST,
            Self::AuthRequired | Self::AuthInvalid => StatusCode::UNAUTHORIZED,
            Self::SessionRequired | Self::NoPassword => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            Self::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidInput { .. } => "input.invalid",
            Self::AuthRequired => "auth.required",
            Self::AuthInvalid => "auth.invalid",
            Self::SessionRequired => "auth.session_required",
            Self::NoPassword => "auth.no_password",
            Self::NotFound => "route.not_found",
            Self::MethodNotAllowed => "route.method_not_allowed",
            Self::RateLimited { .. } => "rate.limited",
            Self::Internal { .. } => "internal",
            Self::TooLarge => "input.too_large",
        }
    }
}

impl From<anyhow::Error> for Error {
    fn from(error: anyhow::Error) -> Self {
        tracing::warn!(%error, "admin request failed");
        Self::internal(error.to_string())
    }
}

#[derive(Serialize)]
struct Envelope {
    error: Body,
}

#[derive(Serialize)]
struct Body {
    code: &'static str,
    message: String,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let retry_after = match &self {
            Self::RateLimited { retry_after_secs } => Some(*retry_after_secs),
            _ => None,
        };
        let mut response = (
            self.status(),
            Json(Envelope {
                error: Body {
                    code: self.code(),
                    message: self.to_string(),
                },
            }),
        )
            .into_response();
        if let Some(seconds) = retry_after {
            response.headers_mut().insert(
                header::RETRY_AFTER,
                HeaderValue::from_str(&seconds.to_string()).expect("retry-after is digits"),
            );
        }
        response
    }
}
