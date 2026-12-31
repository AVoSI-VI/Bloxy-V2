//! The only path to Argon2 verification.

use std::net::IpAddr;

use crate::config::MAX_PASSWORD_BYTES;
use crate::error::Error;

use super::{verify_password, AuthState};

impl AuthState {
    /// Checks `password` for `ip`. Success clears the lockout key. Failure
    /// records it and waits `login_failure_delay`. A full verification
    /// semaphore is `auth.busy` and does not count as a failure.
    pub async fn attempt_password(&self, ip: IpAddr, password: &str) -> Result<(), Error> {
        if let Err(retry_after) = self.lockout.begin(ip) {
            tracing::warn!(%ip, "admin password check locked out");
            return Err(Error::rate_limited(retry_after));
        }

        if password.len() > MAX_PASSWORD_BYTES {
            self.lockout.finish_failure(ip);
            tracing::warn!(%ip, "admin password rejected: too long");
            tokio::time::sleep(self.login_failure_delay).await;
            return Err(Error::AuthInvalid);
        }

        let permit = match tokio::time::timeout(
            self.verify_wait,
            self.verify_permits.clone().acquire_owned(),
        )
        .await
        {
            Ok(Ok(permit)) => permit,
            _ => {
                self.lockout.finish_cancel(ip);
                tracing::warn!(%ip, "admin password verification busy");
                return Err(Error::auth_busy());
            }
        };

        let Some(hash) = self.credentials().password_hash else {
            drop(permit);
            self.lockout.finish_cancel(ip);
            return Err(Error::NoPassword);
        };

        #[cfg(test)]
        self.verifications
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);

        let password = password.to_owned();
        let accepted =
            match tokio::task::spawn_blocking(move || verify_password(&hash, &password)).await {
                Ok(accepted) => accepted,
                Err(error) => {
                    tracing::error!(%error, "password verification task failed");
                    false
                }
            };
        drop(permit);

        if accepted {
            self.lockout.finish_success(ip);
            Ok(())
        } else {
            self.lockout.finish_failure(ip);
            tracing::warn!(%ip, "admin password check failed");
            tokio::time::sleep(self.login_failure_delay).await;
            Err(Error::AuthInvalid)
        }
    }
}
