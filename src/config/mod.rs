//! On-disk configuration. Serialised as JSON so the admin UI can round-trip it
//! without a second schema.

mod limits;
mod source;
mod validate;
mod validate_limits;

use std::net::SocketAddr;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub use limits::*;
pub use source::ListSource;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub proxy: ProxyConfig,
    pub dns: DnsConfig,
    pub filtering: FilteringConfig,
    pub admin: AdminConfig,
    pub limits: LimitsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProxyConfig {
    pub enabled: bool,
    pub listen: SocketAddr,
    /// When false, CONNECT requests are tunnelled opaquely and only the
    /// hostname can be filtered.
    pub mitm_enabled: bool,
    /// Hosts that are always tunnelled without interception. Entries match the
    /// host itself and any subdomain of it. Useful for certificate-pinned apps.
    pub mitm_bypass: Vec<String>,
    /// When true, private LAN destinations are refused as well as loopback,
    /// link-local and bloxy's own listeners.
    pub block_private_networks: bool,
    /// Ports `CONNECT` may name. Default `[443]`.
    pub allowed_connect_ports: Vec<u16>,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            listen: "127.0.0.1:8080".parse().unwrap(),
            mitm_enabled: true,
            mitm_bypass: Vec::new(),
            block_private_networks: false,
            allowed_connect_ports: vec![443],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlockResponse {
    /// Answer with NXDOMAIN. Cheapest for the client, but some stacks retry.
    NxDomain,
    /// Answer with 0.0.0.0 / :: so the connection fails fast locally.
    NullAddress,
    /// Answer with REFUSED.
    Refused,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DnsConfig {
    pub enabled: bool,
    pub listen: SocketAddr,
    /// Tried in order; the first to answer within `upstream_timeout_ms` wins.
    pub upstreams: Vec<SocketAddr>,
    pub upstream_timeout_ms: u64,
    pub block_response: BlockResponse,
    /// TTL handed out on blackholed answers.
    pub block_ttl: u32,
    pub blocklists: Vec<ListSource>,
    /// Individually blocked domains. Each also blocks its subdomains.
    pub blocked_domains: Vec<String>,
    /// Takes precedence over both blocklists and `blocked_domains`.
    pub allowed_domains: Vec<String>,
}

impl Default for DnsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            listen: "127.0.0.1:5353".parse().unwrap(),
            upstreams: vec!["1.1.1.1:53".parse().unwrap(), "9.9.9.9:53".parse().unwrap()],
            upstream_timeout_ms: 3000,
            block_response: BlockResponse::NullAddress,
            block_ttl: 60,
            blocklists: vec![ListSource::new(
                "StevenBlack unified hosts",
                "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts",
                true,
            )],
            blocked_domains: Vec::new(),
            allowed_domains: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FilteringConfig {
    pub enabled: bool,
    /// Inject element-hiding CSS and scriptlets into HTML responses. Requires
    /// MITM. Requests for documents advertise gzip, deflate, brotli and zstd
    /// so an origin cannot pick a coding that would skip rewriting.
    pub cosmetic_filtering: bool,
    pub lists: Vec<ListSource>,
    /// Extra rules in uBlock Origin / Adblock Plus syntax.
    pub custom_rules: Vec<String>,
    /// Resource library URL. Field-level default so an existing `filtering`
    /// object still gets the project URL. `null` turns scriptlets off.
    #[serde(default = "default_resources_url")]
    pub resources_url: Option<String>,
}

impl Default for FilteringConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            cosmetic_filtering: true,
            lists: vec![
                trusted_list(
                    "uBO filters",
                    "https://ublockorigin.github.io/uAssets/filters/filters.txt",
                    true,
                ),
                trusted_list(
                    "uBO badware",
                    "https://ublockorigin.github.io/uAssets/filters/badware.txt",
                    true,
                ),
                trusted_list(
                    "uBO privacy",
                    "https://ublockorigin.github.io/uAssets/filters/privacy.txt",
                    true,
                ),
                trusted_list(
                    "EasyList",
                    "https://easylist.to/easylist/easylist.txt",
                    false,
                ),
                trusted_list(
                    "EasyPrivacy",
                    "https://easylist.to/easylist/easyprivacy.txt",
                    false,
                ),
            ],
            custom_rules: Vec::new(),
            resources_url: default_resources_url(),
        }
    }
}

fn default_resources_url() -> Option<String> {
    Some(DEFAULT_RESOURCES_URL.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AdminConfig {
    pub listen: SocketAddr,
    /// When false, the admin interface accepts every request. Default on.
    ///
    /// This default has to be field-level. `#[serde(default)]` on the struct
    /// fills a missing field from the field type, and `bool` defaults to
    /// `false`, so a `config.json` that already has an `admin` object would
    /// otherwise turn authentication off.
    #[serde(default = "default_true")]
    pub auth_required: bool,
    /// Terminate TLS on the admin listener with a certificate from the local CA.
    #[serde(default)]
    pub tls_enabled: bool,
    /// Name on that certificate. When unset, the listen address's IP is used.
    #[serde(default)]
    pub tls_hostname: Option<String>,
    /// Extra names accepted in `Host` on `/api/*`.
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
}

impl Default for AdminConfig {
    fn default() -> Self {
        Self {
            listen: "127.0.0.1:8081".parse().unwrap(),
            auth_required: true,
            tls_enabled: false,
            tls_hostname: None,
            allowed_hosts: Vec::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn trusted_list(name: &str, url: &str, trusted: bool) -> ListSource {
    let mut source = ListSource::new(name, url, true);
    source.trusted = Some(trusted);
    source
}

impl Config {
    /// Parses JSON, tolerating a leading UTF-8 byte order mark.
    pub fn parse(text: &str) -> Result<Self> {
        // Windows editors commonly save UTF-8 with a byte order mark, which
        // JSON does not permit.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut config: Self = serde_json::from_str(text).context("parsing config")?;
        config.resolve_list_trust();
        Ok(config)
    }

    /// Apply the default trust of a missing `trusted` key on filter lists.
    pub fn resolve_list_trust(&mut self) {
        source::resolve_filter_trust(&mut self.filtering.lists);
    }

    /// DNS blocklists followed by filter lists, in configuration order.
    pub fn list_sources(&self) -> Vec<ListSource> {
        self.dns
            .blocklists
            .iter()
            .chain(self.filtering.lists.iter())
            .cloned()
            .collect()
    }

    /// URLs whose cache files must be kept: every list, plus the library.
    pub fn cache_urls(&self) -> Vec<String> {
        let mut urls: Vec<String> = self
            .list_sources()
            .into_iter()
            .map(|source| source.url)
            .collect();
        if let Some(url) = &self.filtering.resources_url {
            urls.push(url.clone());
        }
        urls
    }

    /// Synthetic list source used to download and report the resource library.
    pub fn library_source(&self) -> Option<ListSource> {
        self.filtering
            .resources_url
            .as_ref()
            .map(|url| ListSource::new("Resource library", url.clone(), true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_utf8_byte_order_mark() {
        let loaded = Config::parse("\u{feff}{\"admin\":{\"listen\":\"127.0.0.1:9999\"}}").unwrap();
        assert_eq!(loaded.admin.listen.port(), 9999);
    }

    #[test]
    fn missing_sections_fall_back_to_defaults() {
        let loaded = Config::parse("{}").unwrap();
        assert_eq!(loaded.proxy.listen, Config::default().proxy.listen);
        assert!(loaded.filtering.enabled);
        assert_eq!(
            loaded.filtering.resources_url.as_deref(),
            Some(DEFAULT_RESOURCES_URL)
        );
        assert!(loaded.admin.auth_required);
        assert!(!loaded.admin.tls_enabled);
        assert!(loaded.admin.tls_hostname.is_none());
        assert!(loaded.admin.allowed_hosts.is_empty());
        assert_eq!(loaded.limits, LimitsConfig::default());
    }

    #[test]
    fn filtering_defaults_hold_when_the_section_already_exists() {
        let loaded = Config::parse("{\"filtering\":{\"enabled\":true}}").unwrap();
        assert_eq!(
            loaded.filtering.resources_url.as_deref(),
            Some(DEFAULT_RESOURCES_URL)
        );
        let off = Config::parse("{\"filtering\":{\"resources_url\":null}}").unwrap();
        assert!(off.filtering.resources_url.is_none());
    }

    #[test]
    fn admin_defaults_hold_when_the_section_already_exists() {
        let loaded = Config::parse("{\"admin\":{\"listen\":\"127.0.0.1:8081\"}}").unwrap();
        assert!(loaded.admin.auth_required);
        assert!(!loaded.admin.tls_enabled);
        assert!(loaded.admin.tls_hostname.is_none());
        assert!(loaded.admin.allowed_hosts.is_empty());
    }

    #[test]
    fn missing_connect_ports_default_to_443() {
        let loaded = Config::parse("{\"proxy\":{\"listen\":\"127.0.0.1:8080\"}}").unwrap();
        assert_eq!(loaded.proxy.allowed_connect_ports, vec![443]);
    }

    #[test]
    fn unknown_keys_are_rejected_rather_than_silently_ignored() {
        assert!(Config::parse("{\"proxy\":{\"lissten\":\"127.0.0.1:1\"}}").is_err());
    }

    #[test]
    fn partial_limits_keep_the_other_defaults() {
        let loaded = Config::parse("{\"limits\":{\"max_events\":10}}").unwrap();
        assert_eq!(loaded.limits.max_events, 10);
        assert_eq!(
            loaded.limits.list_fetch_concurrency,
            DEFAULT_LIST_FETCH_CONCURRENCY
        );
    }

    #[test]
    fn list_sources_chains_dns_then_filter_lists() {
        let config = Config::default();
        let sources = config.list_sources();
        assert_eq!(sources.len(), 6);
        assert_eq!(sources[0].url, config.dns.blocklists[0].url);
        assert_eq!(sources[1].url, config.filtering.lists[0].url);
    }
}
