//! One admin-API error type, rendered as `{"error":{"code","message"}}`.

use std::time::Duration;

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

/// Persistence failure. Converts to `503 store.unavailable`.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct StoreError {
    message: String,
}

impl StoreError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl From<std::io::Error> for StoreError {
    fn from(error: std::io::Error) -> Self {
        Self::new(error.to_string())
    }
}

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
    #[error("host not allowed")]
    HostNotAllowed,
    #[error("not found")]
    NotFound,
    #[error("method not allowed")]
    MethodNotAllowed,
    #[error("too many attempts; try again in {retry_after_secs} seconds")]
    RateLimited { retry_after_secs: u64 },
    #[error("too many password checks in flight")]
    AuthBusy,
    #[error("{message}")]
    Internal { message: String },
    #[error("request body is too large")]
    TooLarge,
    #[error("{message}")]
    StoreUnavailable { message: String },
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

    pub fn auth_busy() -> Self {
        Self::AuthBusy
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::InvalidInput { .. } => StatusCode::BAD_REQUEST,
            Self::AuthRequired | Self::AuthInvalid => StatusCode::UNAUTHORIZED,
            Self::SessionRequired | Self::NoPassword | Self::HostNotAllowed => {
                StatusCode::FORBIDDEN
            }
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            Self::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::AuthBusy | Self::StoreUnavailable { .. } => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidInput { .. } => "input.invalid",
            Self::AuthRequired => "auth.required",
            Self::AuthInvalid => "auth.invalid",
            Self::SessionRequired => "auth.session_required",
            Self::NoPassword => "auth.no_password",
            Self::HostNotAllowed => "host.not_allowed",
            Self::NotFound => "route.not_found",
            Self::MethodNotAllowed => "route.method_not_allowed",
            Self::RateLimited { .. } => "rate.limited",
            Self::AuthBusy => "auth.busy",
            Self::Internal { .. } => "internal",
            Self::TooLarge => "input.too_large",
            Self::StoreUnavailable { .. } => "store.unavailable",
        }
    }
}

impl From<StoreError> for Error {
    fn from(error: StoreError) -> Self {
        tracing::warn!(%error, "store operation failed");
        Self::StoreUnavailable {
            message: error.to_string(),
        }
    }
}

impl From<anyhow::Error> for Error {
    fn from(error: anyhow::Error) -> Self {
        if let Some(store) = error.downcast_ref::<StoreError>() {
            return Self::from(StoreError::new(store.to_string()));
        }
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
            Self::AuthBusy => Some(1),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn kinds() -> Vec<Error> {
        vec![
            Error::invalid_input("x"),
            Error::AuthRequired,
            Error::AuthInvalid,
            Error::SessionRequired,
            Error::NoPassword,
            Error::HostNotAllowed,
            Error::NotFound,
            Error::MethodNotAllowed,
            Error::rate_limited(Duration::from_secs(1)),
            Error::AuthBusy,
            Error::internal("x"),
            Error::TooLarge,
            Error::StoreUnavailable {
                message: "x".into(),
            },
        ]
    }

    #[test]
    fn every_error_kind_has_a_unique_code_listed_in_the_api_docs() {
        let docs = include_str!("../docs/api.md");
        let mut seen = HashSet::new();
        for error in kinds() {
            let code = error.code();
            assert!(seen.insert(code), "duplicate error code {code}");
            assert!(
                docs.contains(&format!("`{code}`")),
                "docs/api.md is missing error code {code}"
            );
        }
    }
}
