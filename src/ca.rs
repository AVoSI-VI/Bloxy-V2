//! The local certificate authority used for TLS interception.
//!
//! A single CA key pair is generated on first run and persisted. Leaf
//! certificates are minted on demand per hostname and cached, so a repeat visit
//! to a host costs nothing.

use std::net::IpAddr;
use std::sync::Arc;

use anyhow::{Context, Result};
use moka::sync::Cache;
use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa,
    Issuer, KeyPair, KeyUsagePurpose, SanType, SerialNumber,
};
use rustls::ServerConfig;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use time::Duration as TimeDuration;

use crate::clock::Clock;
use crate::config::{LimitsConfig, CA_VALIDITY_DAYS, LEAF_BACKDATE_HOURS, LEAF_VALIDITY_DAYS};
use crate::store::{CaMaterial, Store};

pub struct CertAuthority {
    issuer: Issuer<'static, KeyPair>,
    /// Sent alongside every leaf so clients that want the full chain get it.
    ca_der: CertificateDer<'static>,
    ca_pem: String,
    /// One key pair reused by every leaf. Minting a fresh key per host would
    /// dominate handshake cost and buys nothing here.
    leaf_key: KeyPair,
    leaf_key_der: PrivateKeyDer<'static>,
    cache: Cache<String, Arc<ServerConfig>>,
    clock: Arc<dyn Clock>,
    fingerprint: String,
}

impl CertAuthority {
    /// Loads the CA from the store, generating and persisting a new one if
    /// neither file exists. Exactly one file present is an error.
    pub fn load_or_create(
        store: &dyn Store,
        clock: Arc<dyn Clock>,
        limits: &LimitsConfig,
    ) -> Result<Self> {
        let (ca_pem, key_pem) = match store.load_ca()? {
            Some(material) => (material.cert_pem, material.key_pem),
            None => {
                let (cert_pem, key_pem) = generate_ca(clock.as_ref())?;
                store.save_ca(&CaMaterial {
                    cert_pem: cert_pem.clone(),
                    key_pem: key_pem.clone(),
                })?;
                tracing::info!(store = %store.describe(), "generated a new certificate authority");
                (cert_pem, key_pem)
            }
        };

        let ca_key = KeyPair::from_pem(&key_pem).context("parsing CA private key")?;
        let issuer = Issuer::from_ca_cert_pem(&ca_pem, ca_key).context("loading CA certificate")?;

        let ca_der = pem_to_der(&ca_pem).context("decoding CA certificate")?;

        let leaf_key = KeyPair::generate().context("generating leaf key pair")?;
        let leaf_key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));

        let fingerprint = format_fingerprint(ca_der.as_ref());

        Ok(Self {
            issuer,
            ca_der,
            ca_pem,
            leaf_key,
            leaf_key_der,
            cache: Cache::builder()
                .max_capacity(limits.cert_cache_hosts)
                .time_to_live(limits.cert_cache_ttl())
                .build(),
            clock,
            fingerprint,
        })
    }

    /// The CA certificate in PEM form, for the client to install as a trust
    /// anchor.
    pub fn ca_pem(&self) -> &str {
        &self.ca_pem
    }

    /// Lowercase hex SHA-256 of the CA certificate, so the user can verify what
    /// they installed. Colon-separated pairs; the admin UI shows this as-is.
    pub fn fingerprint(&self) -> String {
        self.fingerprint.clone()
    }

    pub fn cached_hosts(&self) -> u64 {
        self.cache.entry_count()
    }

    /// Returns a ready-to-use rustls config presenting a certificate for
    /// `host`, minting and caching one if needed.
    pub fn server_config_for(&self, host: &str) -> Result<Arc<ServerConfig>> {
        let host = crate::net_guard::strip_brackets(host).to_ascii_lowercase();
        self.cache
            .try_get_with(host.clone(), || {
                self.build_server_config(&host).map(Arc::new)
            })
            .map_err(|error| anyhow::anyhow!("{error}"))
    }

    fn build_server_config(&self, host: &str) -> Result<ServerConfig> {
        let leaf = self.mint_leaf(host)?;

        let mut config = ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(
                vec![leaf, self.ca_der.clone()],
                self.leaf_key_der.clone_key(),
            )
            .context("building rustls server config")?;

        // The interception path speaks HTTP/1.1 only, so never negotiate h2.
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(config)
    }

    fn mint_leaf(&self, host: &str) -> Result<CertificateDer<'static>> {
        let san = match host.parse::<IpAddr>() {
            Ok(ip) => SanType::IpAddress(ip),
            Err(_) => SanType::DnsName(
                host.to_string()
                    .try_into()
                    .with_context(|| format!("{host} is not a usable DNS name"))?,
            ),
        };

        let mut params = CertificateParams::default();
        params.subject_alt_names = vec![san];
        params.not_before = self.clock.now_utc() - TimeDuration::hours(LEAF_BACKDATE_HOURS);
        params.not_after = self.clock.now_utc() + TimeDuration::days(LEAF_VALIDITY_DAYS);
        params.serial_number = Some(SerialNumber::from(rand::random::<u64>()));
        params.is_ca = IsCa::NoCa;
        params.key_usages = vec![
            KeyUsagePurpose::DigitalSignature,
            KeyUsagePurpose::KeyEncipherment,
        ];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];

        let mut name = DistinguishedName::new();
        name.push(DnType::CommonName, host);
        params.distinguished_name = name;

        let cert = params
            .signed_by(&self.leaf_key, &self.issuer)
            .with_context(|| format!("signing certificate for {host}"))?;
        Ok(cert.der().clone())
    }
}

fn generate_ca(clock: &dyn Clock) -> Result<(String, String)> {
    let key = KeyPair::generate().context("generating CA key pair")?;

    let mut params = CertificateParams::default();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.not_before = clock.now_utc() - TimeDuration::hours(LEAF_BACKDATE_HOURS);
    params.not_after = clock.now_utc() + TimeDuration::days(CA_VALIDITY_DAYS);
    params.serial_number = Some(SerialNumber::from(rand::random::<u64>()));
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];

    let mut name = DistinguishedName::new();
    name.push(DnType::CommonName, "bloxy Root CA");
    name.push(DnType::OrganizationName, "bloxy");
    params.distinguished_name = name;

    let cert = params.self_signed(&key).context("self-signing CA")?;
    Ok((cert.pem(), key.serialize_pem()))
}

fn pem_to_der(pem: &str) -> Result<CertificateDer<'static>> {
    let mut reader = std::io::BufReader::new(pem.as_bytes());
    let first = rustls_pemfile::certs(&mut reader)
        .next()
        .context("PEM contained no certificate")?
        .context("malformed PEM certificate")?;
    Ok(first)
}

fn format_fingerprint(der: &[u8]) -> String {
    let digits = hex(&sha256(der));
    let mut formatted = String::with_capacity(digits.len() + digits.len() / 2);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && index % 2 == 0 {
            formatted.push(':');
        }
        formatted.push(digit);
    }
    formatted
}

pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(data).into()
}

/// Lowercase hex with no separators.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::SystemClock;
    use crate::store::MemStore;

    fn test_ca(store: &MemStore) -> CertAuthority {
        CertAuthority::load_or_create(store, Arc::new(SystemClock), &LimitsConfig::default())
            .unwrap()
    }

    #[test]
    fn generates_then_reloads_the_same_ca() {
        crate::testkit::install_crypto();
        let store = MemStore::new();

        let first = test_ca(&store);
        let second = test_ca(&store);
        assert_eq!(first.ca_pem(), second.ca_pem());
        assert_eq!(first.fingerprint(), second.fingerprint());

        let fingerprint = first.fingerprint();
        let parts: Vec<_> = fingerprint.split(':').collect();
        assert_eq!(parts.len(), 32);
        assert!(parts.iter().all(|part| {
            part.len() == 2
                && part
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        }));
    }

    #[test]
    fn mints_certificates_for_hosts_and_ip_literals() {
        crate::testkit::install_crypto();
        let store = MemStore::new();
        let ca = test_ca(&store);

        assert!(ca.server_config_for("example.com").is_ok());
        assert!(ca.server_config_for("127.0.0.1").is_ok());
    }

    #[test]
    fn hex_is_lowercase_and_has_no_separators() {
        assert_eq!(hex(&[0x00, 0x0a, 0xff]), "000aff");
    }

    #[test]
    fn caches_by_host() {
        crate::testkit::install_crypto();
        let store = MemStore::new();
        let ca = test_ca(&store);

        let first = ca.server_config_for("example.com").unwrap();
        let second = ca.server_config_for("EXAMPLE.com").unwrap();
        assert!(Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn parallel_mints_share_one_config() {
        crate::testkit::install_crypto();
        let store = MemStore::new();
        let ca = Arc::new(test_ca(&store));
        let handles: Vec<_> = (0..20)
            .map(|_| {
                let ca = ca.clone();
                std::thread::spawn(move || ca.server_config_for("parallel.test").unwrap())
            })
            .collect();
        let configs: Vec<_> = handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect();
        assert!(configs
            .windows(2)
            .all(|pair| Arc::ptr_eq(&pair[0], &pair[1])));
    }
}
