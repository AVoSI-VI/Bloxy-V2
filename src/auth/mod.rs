//! Admin credentials. The password and the API token live in their own file,
//! never in `config.json`, which the admin API returns and the UI edits whole.

pub(crate) mod cli;
pub(crate) mod lockout;
pub(crate) mod session;
mod verify;

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;

use crate::ca;
use crate::clock::Clock;
use crate::config::{LimitsConfig, MAX_PASSWORD_BYTES, MIN_PASSWORD_CHARS};
use crate::store::Store;

/// How often `credentials()` may re-read the store.
const CREDENTIALS_RELOAD: Duration = Duration::from_secs(1);

/// Compared when no API token is stored, so that case does the same SHA-256
/// work as a wrong token. 64 hex characters, the length of a real hash.
const DUMMY_TOKEN_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Credentials {
    pub password_hash: Option<String>,
    pub api_token_hash: Option<String>,
}

impl Credentials {
    /// Constant-time token check. A missing token is compared with a dummy
    /// hash of the same length, so the two answers take the same path.
    pub fn accepts_token(&self, presented: &str) -> bool {
        let stored = self.api_token_hash.as_deref().unwrap_or(DUMMY_TOKEN_HASH);
        let matches = token_matches(stored, presented);
        self.api_token_hash.is_some() && matches
    }
}

struct Reload {
    revision: u64,
    last_check: Instant,
}

/// Password hash, API token hash, and the in-memory session and lockout state.
pub struct AuthState {
    store: Arc<dyn Store>,
    clock: Arc<dyn Clock>,
    credentials: RwLock<Credentials>,
    reload: Mutex<Reload>,
    update_lock: Mutex<()>,
    pub sessions: session::Store,
    pub lockout: lockout::Tracker,
    pub login_failure_delay: std::time::Duration,
    verify_permits: Arc<Semaphore>,
    verify_wait: Duration,
    #[cfg(test)]
    verifications: std::sync::atomic::AtomicUsize,
}

impl AuthState {
    pub fn load(
        store: Arc<dyn Store>,
        clock: Arc<dyn Clock>,
        limits: &LimitsConfig,
    ) -> Result<Self> {
        let credentials = store.load_credentials()?;
        let revision = store.credentials_revision()?;
        Ok(Self {
            credentials: RwLock::new(credentials),
            reload: Mutex::new(Reload {
                revision,
                last_check: clock.now(),
            }),
            update_lock: Mutex::new(()),
            sessions: session::Store::new(
                clock.clone(),
                limits.session_idle(),
                limits.max_sessions,
            ),
            lockout: lockout::Tracker::new(
                clock.clone(),
                limits.lockout_failures,
                limits.lockout_window(),
                limits.lockout_max_tracked,
            ),
            login_failure_delay: limits.login_failure_delay(),
            verify_permits: Arc::new(Semaphore::new(limits.max_password_verifications)),
            verify_wait: Duration::from_millis(crate::config::ATTEMPT_PERMIT_WAIT_MS),
            store,
            clock,
            #[cfg(test)]
            verifications: std::sync::atomic::AtomicUsize::new(0),
        })
    }

    pub fn credentials(&self) -> Credentials {
        self.maybe_reload();
        self.credentials.read().clone()
    }

    /// Reloads, mutates, saves, then swaps, all under one mutex. A failed
    /// write leaves the previous credentials in place.
    pub fn update(&self, change: impl FnOnce(&mut Credentials)) -> Result<()> {
        let _guard = self.update_lock.lock();
        let mut credentials = self.store.load_credentials()?;
        change(&mut credentials);
        self.store.save_credentials(&credentials)?;
        *self.credentials.write() = credentials;
        let revision = self.store.credentials_revision()?;
        *self.reload.lock() = Reload {
            revision,
            last_check: self.clock.now(),
        };
        Ok(())
    }

    /// Issues a new API token and stores its hash. The previous token stops
    /// working. The password hash is left in place.
    pub fn issue_token(&self) -> Result<String> {
        let (token, hash) = new_api_token();
        self.update(|credentials| credentials.api_token_hash = Some(hash))?;
        Ok(token)
    }

    pub fn revoke_token(&self) -> Result<()> {
        self.update(|credentials| credentials.api_token_hash = None)
    }

    fn maybe_reload(&self) {
        let now = self.clock.now();
        let mut reload = self.reload.lock();
        if now.saturating_duration_since(reload.last_check) < CREDENTIALS_RELOAD {
            return;
        }
        reload.last_check = now;
        let Ok(revision) = self.store.credentials_revision() else {
            return;
        };
        if revision == reload.revision {
            return;
        }
        if let Ok(credentials) = self.store.load_credentials() {
            *self.credentials.write() = credentials;
            reload.revision = revision;
        }
    }

    #[cfg(test)]
    pub fn verification_count(&self) -> usize {
        self.verifications.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Drops the one-second cache so a test can observe an external save
    /// without advancing the clock through `AppState`.
    #[cfg(test)]
    pub fn expire_credentials_cache(&self) {
        self.reload.lock().last_check = self
            .clock
            .now()
            .checked_sub(CREDENTIALS_RELOAD)
            .unwrap_or_else(|| self.clock.now());
        self.maybe_reload();
    }

    #[cfg(test)]
    pub async fn hold_verify_permits(&self) -> Vec<tokio::sync::OwnedSemaphorePermit> {
        let mut held = Vec::new();
        let count = self.verify_permits.available_permits();
        for _ in 0..count {
            held.push(self.verify_permits.clone().acquire_owned().await.unwrap());
        }
        held
    }
}

/// Length rule, hashing and saving. Leaves any existing API token in place.
pub fn set_password(store: &dyn Store, password: &str) -> Result<()> {
    check_password(password)?;
    let mut credentials = store.load_credentials()?;
    credentials.password_hash = Some(hash_password(password)?);
    store.save_credentials(&credentials)?;
    Ok(())
}

/// Issues a new API token and stores its hash. Leaves any password in place.
pub fn issue_token(store: &dyn Store) -> Result<String> {
    let (token, hash) = new_api_token();
    let mut credentials = store.load_credentials()?;
    credentials.api_token_hash = Some(hash);
    store.save_credentials(&credentials)?;
    Ok(token)
}

pub(crate) fn check_password(password: &str) -> Result<()> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        anyhow::bail!("password must be at least {MIN_PASSWORD_CHARS} characters");
    }
    if password.len() > MAX_PASSWORD_BYTES {
        anyhow::bail!("password must be at most {MAX_PASSWORD_BYTES} bytes");
    }
    Ok(())
}

/// Argon2id PHC string, using `Argon2::default()` parameters.
pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|error| anyhow::anyhow!("hashing the password: {error}"))?;
    Ok(hash.to_string())
}

/// `false` for a wrong password and for a hash this build cannot parse.
///
/// Callers must run this through `spawn_blocking`. Argon2id takes tens of
/// milliseconds and would stall every other admin request on a worker thread.
pub fn verify_password(hash: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// `(token text, sha256 hex)`. The text is `bloxy_` plus 32 random bytes.
pub fn new_api_token() -> (String, String) {
    let bytes: [u8; 32] = rand::random();
    let token = format!("{}{}", crate::config::TOKEN_PREFIX, ca::hex(&bytes));
    let hash = ca::hex(&ca::sha256(token.as_bytes()));
    (token, hash)
}

/// Constant-time compare of a stored SHA-256 hex against `presented`.
pub fn token_matches(hash_hex: &str, presented: &str) -> bool {
    let actual = ca::hex(&ca::sha256(presented.as_bytes()));
    bool::from(hash_hex.as_bytes().ct_eq(actual.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;
    use crate::store::{MemStore, Store};

    fn store() -> Arc<MemStore> {
        Arc::new(MemStore::new())
    }

    #[test]
    fn password_hash_verifies_and_rejects_a_wrong_password() {
        let hash = hash_password("correct-horse").unwrap();
        assert!(verify_password(&hash, "correct-horse"));
        assert!(!verify_password(&hash, "wrong-horse"));
    }

    #[test]
    fn malformed_password_hash_is_a_rejection() {
        assert!(!verify_password("not-a-phc-string", "correct-horse"));
        assert!(!verify_password("", "correct-horse"));
    }

    #[test]
    fn token_hash_matches_only_the_issued_token() {
        let (token, hash) = new_api_token();
        assert!(token.starts_with("bloxy_"));
        assert_eq!(token.len(), "bloxy_".len() + 64);
        assert_eq!(hash, ca::hex(&ca::sha256(token.as_bytes())));
        assert!(token_matches(&hash, &token));
        assert_eq!(DUMMY_TOKEN_HASH.len(), hash.len());

        let mut changed = token.clone();
        let last = changed.pop().unwrap();
        changed.push(if last == 'a' { 'b' } else { 'a' });
        assert!(!token_matches(&hash, &changed));
    }

    #[test]
    fn a_missing_token_does_not_match_an_empty_or_dummy_presentation() {
        let credentials = Credentials::default();
        assert!(!credentials.accepts_token(""));
        assert!(!credentials.accepts_token(DUMMY_TOKEN_HASH));
        assert!(!credentials.accepts_token("bloxy_not-a-real-token"));
    }

    #[test]
    fn credentials_round_trip_and_a_missing_file_is_empty() {
        let store = store();
        let loaded = store.load_credentials().unwrap();
        assert!(loaded.password_hash.is_none());
        assert!(loaded.api_token_hash.is_none());

        let credentials = Credentials {
            password_hash: Some("$argon2id$example".into()),
            api_token_hash: Some("ab".repeat(32)),
        };
        store.save_credentials(&credentials).unwrap();
        let loaded = store.load_credentials().unwrap();
        assert_eq!(loaded.password_hash, credentials.password_hash);
        assert_eq!(loaded.api_token_hash, credentials.api_token_hash);
    }

    #[test]
    fn update_saves_before_it_swaps() {
        let store = store();
        let clock: Arc<dyn Clock> = Arc::new(ManualClock::new());
        let auth = AuthState::load(store.clone(), clock, &LimitsConfig::default()).unwrap();
        assert!(auth.credentials().password_hash.is_none());

        auth.update(|credentials| {
            credentials.password_hash = Some("stored-hash".into());
        })
        .unwrap();

        assert_eq!(
            auth.credentials().password_hash.as_deref(),
            Some("stored-hash")
        );
        let reloaded = AuthState::load(
            store,
            Arc::new(ManualClock::new()),
            &LimitsConfig::default(),
        )
        .unwrap();
        assert_eq!(
            reloaded.credentials().password_hash.as_deref(),
            Some("stored-hash")
        );
    }

    #[test]
    fn credentials_reread_after_an_external_save() {
        let store = store();
        let clock = Arc::new(ManualClock::new());
        let auth = AuthState::load(store.clone(), clock.clone(), &LimitsConfig::default()).unwrap();
        set_password(store.as_ref(), "long-enough").unwrap();
        assert!(auth.credentials().password_hash.is_none());

        clock.advance(Duration::from_secs(1));
        assert!(auth.credentials().password_hash.is_some());
    }

    #[test]
    fn a_short_or_oversized_password_is_rejected() {
        let store = store();
        assert!(set_password(store.as_ref(), "short")
            .unwrap_err()
            .to_string()
            .contains("at least 8"));
        let long = "x".repeat(MAX_PASSWORD_BYTES + 1);
        assert!(set_password(store.as_ref(), &long)
            .unwrap_err()
            .to_string()
            .contains("at most"));
        assert!(store.load_credentials().unwrap().password_hash.is_none());
    }
}
