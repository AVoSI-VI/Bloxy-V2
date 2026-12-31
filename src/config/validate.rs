//! `Config::validate`: first violation wins, and the message names the key.

use std::collections::HashSet;
use std::net::IpAddr;

use anyhow::{bail, Result};
use url::Url;

use crate::domains;

use super::limits::*;
use super::{Config, ListSource};

impl Config {
    /// Strict validation for the API and for startup, except domain and bypass
    /// entries. Those are checked separately so an existing file can still start.
    pub fn validate(&self) -> Result<()> {
        self.validate_common()?;
        self.validate_domains()?;
        Ok(())
    }

    /// Startup validation: everything except domain and bypass entries, which
    /// are logged and ignored because existing files may contain them.
    pub fn validate_startup(&self) -> Result<()> {
        self.validate_common()?;
        self.log_ignored_domains();
        Ok(())
    }

    fn validate_common(&self) -> Result<()> {
        if !(UPSTREAM_TIMEOUT_MS_MIN..=UPSTREAM_TIMEOUT_MS_MAX)
            .contains(&self.dns.upstream_timeout_ms)
        {
            bail!(
                "dns.upstream_timeout_ms must be between {UPSTREAM_TIMEOUT_MS_MIN} and {UPSTREAM_TIMEOUT_MS_MAX}"
            );
        }
        if self.dns.enabled && self.dns.upstreams.is_empty() {
            bail!("dns.upstreams must not be empty when dns.enabled is true");
        }
        for (index, upstream) in self.dns.upstreams.iter().enumerate() {
            if *upstream == self.dns.listen {
                bail!("dns.upstreams[{index}] must not equal dns.listen");
            }
            if upstream.port() == 0 {
                bail!("dns.upstreams[{index}] must not use port 0");
            }
            if upstream.ip().is_unspecified() {
                bail!("dns.upstreams[{index}] must not be an unspecified address");
            }
        }

        validate_lists("dns.blocklists", &self.dns.blocklists)?;
        validate_lists("filtering.lists", &self.filtering.lists)?;
        if let Some(url) = self.filtering.resources_url.as_deref() {
            validate_list_url("filtering.resources_url", url)?;
            let taken = self
                .dns
                .blocklists
                .iter()
                .chain(self.filtering.lists.iter())
                .any(|list| list.url == url);
            if taken {
                bail!("filtering.resources_url must not equal a list URL");
            }
        }

        if let Some(hostname) = self.admin.tls_hostname.as_deref() {
            if hostname.parse::<IpAddr>().is_err() && domains::normalise(hostname).is_none() {
                bail!("admin.tls_hostname must be an IP address or a valid host name");
            }
        }
        for (index, host) in self.admin.allowed_hosts.iter().enumerate() {
            if domains::normalise(host).is_none() {
                bail!("admin.allowed_hosts[{index}] is not a valid host name");
            }
        }

        let mut seen_ports = HashSet::new();
        for (index, port) in self.proxy.allowed_connect_ports.iter().enumerate() {
            if *port == 0 {
                bail!("proxy.allowed_connect_ports[{index}] must be between 1 and 65535");
            }
            if !seen_ports.insert(*port) {
                bail!("proxy.allowed_connect_ports contains the same port more than once");
            }
        }

        self.limits.validate()?;
        Ok(())
    }

    fn validate_domains(&self) -> Result<()> {
        validate_domain_list("dns.blocked_domains", &self.dns.blocked_domains, false)?;
        validate_domain_list("dns.allowed_domains", &self.dns.allowed_domains, false)?;
        validate_domain_list("proxy.mitm_bypass", &self.proxy.mitm_bypass, true)?;
        Ok(())
    }

    fn log_ignored_domains(&self) {
        log_bad_domains("dns.blocked_domains", &self.dns.blocked_domains, false);
        log_bad_domains("dns.allowed_domains", &self.dns.allowed_domains, false);
        log_bad_domains("proxy.mitm_bypass", &self.proxy.mitm_bypass, true);
    }
}

fn validate_lists(key: &str, lists: &[ListSource]) -> Result<()> {
    let mut seen = HashSet::new();
    for (index, list) in lists.iter().enumerate() {
        if list.name.trim().is_empty() {
            bail!("{key}[{index}].name must not be empty");
        }
        validate_list_url(&format!("{key}[{index}].url"), &list.url)?;
        if !seen.insert(list.url.as_str()) {
            bail!("{key} contains the same URL more than once");
        }
    }
    Ok(())
}

fn validate_list_url(key: &str, value: &str) -> Result<()> {
    let parsed = Url::parse(value).map_err(|_| anyhow::anyhow!("{key} is not a valid URL"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        bail!("{key} must use http or https");
    }
    if parsed.host_str().is_none() {
        bail!("{key} must have a host");
    }
    Ok(())
}

fn validate_domain_list(key: &str, entries: &[String], bypass: bool) -> Result<()> {
    for (index, entry) in entries.iter().enumerate() {
        if normalise_entry(entry, bypass).is_none() {
            bail!("{key}[{index}] is not a valid host name");
        }
    }
    Ok(())
}

fn log_bad_domains(key: &str, entries: &[String], bypass: bool) {
    for entry in entries {
        if normalise_entry(entry, bypass).is_none() {
            tracing::warn!(key, entry, "ignoring invalid domain entry");
        }
    }
}

fn normalise_entry(entry: &str, bypass: bool) -> Option<String> {
    let normalised = if bypass {
        domains::normalise_bypass(entry)
    } else {
        domains::normalise(entry)
    };
    normalised.map(|value| value.into_owned())
}

#[cfg(test)]
mod tests {
    use crate::config::Config;

    fn message(config: &Config) -> String {
        config.validate().unwrap_err().to_string()
    }

    #[test]
    fn default_config_is_valid() {
        Config::default().validate().unwrap();
        Config::default().validate_startup().unwrap();
    }

    #[test]
    fn zero_upstream_timeout_is_rejected() {
        let mut config = Config::default();
        config.dns.upstream_timeout_ms = 0;
        assert!(message(&config).contains("dns.upstream_timeout_ms"));
    }

    #[test]
    fn empty_upstreams_are_rejected_when_dns_is_enabled() {
        let mut config = Config::default();
        config.dns.upstreams.clear();
        assert!(message(&config).contains("dns.upstreams"));
    }

    #[test]
    fn empty_upstreams_are_allowed_when_dns_is_disabled() {
        let mut config = Config::default();
        config.dns.enabled = false;
        config.dns.upstreams.clear();
        config.validate().unwrap();
    }

    #[test]
    fn upstream_equal_to_listen_is_rejected() {
        let mut config = Config::default();
        config.dns.upstreams = vec![config.dns.listen];
        assert!(message(&config).contains("dns.listen"));
    }

    #[test]
    fn upstream_port_zero_is_rejected() {
        let mut config = Config::default();
        config.dns.upstreams = vec!["1.1.1.1:0".parse().unwrap()];
        assert!(message(&config).contains("port 0"));
    }

    #[test]
    fn unspecified_upstream_is_rejected() {
        let mut config = Config::default();
        config.dns.upstreams = vec!["0.0.0.0:53".parse().unwrap()];
        assert!(message(&config).contains("unspecified"));
    }

    #[test]
    fn empty_list_name_is_rejected() {
        let mut config = Config::default();
        config.dns.blocklists[0].name.clear();
        assert!(message(&config).contains("name"));
    }

    #[test]
    fn non_http_list_url_is_rejected() {
        let mut config = Config::default();
        config.filtering.lists[0].url = "ftp://example.com/list.txt".into();
        assert!(message(&config).contains("http or https"));
    }

    #[test]
    fn list_url_without_host_is_rejected() {
        let mut config = Config::default();
        config.filtering.lists[0].url = "https://".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn duplicate_list_url_is_rejected() {
        let mut config = Config::default();
        let duplicate = config.filtering.lists[0].clone();
        config.filtering.lists.push(duplicate);
        assert!(message(&config).contains("same URL"));
    }

    #[test]
    fn invalid_blocked_domain_is_rejected_by_the_api_check() {
        let mut config = Config::default();
        config.dns.blocked_domains = vec!["not a host".into()];
        assert!(message(&config).contains("dns.blocked_domains"));
    }

    #[test]
    fn invalid_domain_does_not_fail_startup() {
        let mut config = Config::default();
        config.dns.blocked_domains = vec!["not a host".into()];
        config.validate_startup().unwrap();
    }

    #[test]
    fn bypass_entry_may_have_a_leading_dot() {
        let mut config = Config::default();
        config.proxy.mitm_bypass = vec![".pinned.test".into()];
        config.validate().unwrap();
    }

    #[test]
    fn allowed_hosts_must_normalise() {
        let mut config = Config::default();
        config.admin.allowed_hosts = vec!["admin.example".into()];
        config.validate().unwrap();
        config.admin.allowed_hosts = vec!["not a host".into()];
        assert!(message(&config).contains("admin.allowed_hosts"));
    }

    #[test]
    fn tls_hostname_accepts_ip_or_host() {
        let mut config = Config::default();
        config.admin.tls_hostname = Some("127.0.0.1".into());
        config.validate().unwrap();
        config.admin.tls_hostname = Some("admin.example".into());
        config.validate().unwrap();
        config.admin.tls_hostname = Some("not a host".into());
        assert!(message(&config).contains("admin.tls_hostname"));
    }

    #[test]
    fn lockout_failures_cannot_be_switched_off() {
        let mut config = Config::default();
        config.limits.lockout_failures = 0;
        assert!(message(&config).contains("limits.lockout_failures"));
        config.limits.lockout_failures = 101;
        assert!(message(&config).contains("limits.lockout_failures"));
    }

    #[test]
    fn login_failure_delay_is_capped() {
        let mut config = Config::default();
        config.limits.login_failure_delay_ms = 10_001;
        assert!(message(&config).contains("limits.login_failure_delay_ms"));
    }

    #[test]
    fn limits_outside_bounds_are_rejected() {
        let mut config = Config::default();
        config.limits.max_events = 0;
        assert!(message(&config).contains("limits.max_events"));
        config = Config::default();
        config.limits.list_fetch_concurrency = 0;
        assert!(message(&config).contains("limits.list_fetch_concurrency"));
        config = Config::default();
        config.limits.session_idle_secs = 1;
        assert!(message(&config).contains("limits.session_idle_secs"));
        config = Config::default();
        config.limits.max_buffered_body_bytes = 1;
        assert!(message(&config).contains("limits.max_buffered_body_bytes"));
        config = Config::default();
        config.limits.cert_cache_hosts = 0;
        assert!(message(&config).contains("limits.cert_cache_hosts"));
    }

    #[test]
    fn connect_ports_must_be_in_range_and_unique() {
        let mut config = Config::default();
        config.proxy.allowed_connect_ports = vec![0];
        assert!(message(&config).contains("allowed_connect_ports"));
        config.proxy.allowed_connect_ports = vec![443, 443];
        assert!(message(&config).contains("same port"));
        config.proxy.allowed_connect_ports = vec![443, 8443];
        config.validate().unwrap();
        config.proxy.allowed_connect_ports.clear();
        config.validate().unwrap();
    }
}
