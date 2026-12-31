//! Shared test helpers for the crate.

use std::sync::Once;

static CRYPTO: Once = Once::new();

/// Installs the ring crypto provider once for the process. Tests that mint
/// certificates or open TLS connections call this instead of installing inline.
pub fn install_crypto() {
    CRYPTO.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}
