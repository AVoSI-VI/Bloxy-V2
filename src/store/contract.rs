//! One suite run against every [`Store`] implementation.

use crate::auth::Credentials;
use crate::config::Config;

use super::{CaMaterial, FsStore, MemStore, Store};

fn run_contract(store: &dyn Store) {
    missing_state_is_empty(store);
    config_round_trip_and_replace(store);
    credentials_round_trip_and_revision(store);
    ca_round_trip(store);
    list_write_read_meta_prune(store);
}

fn missing_state_is_empty(store: &dyn Store) {
    assert!(store.load_config().unwrap().is_none());
    let credentials = store.load_credentials().unwrap();
    assert!(credentials.password_hash.is_none());
    assert!(credentials.api_token_hash.is_none());
    assert!(store.load_ca().unwrap().is_none());
    assert!(store
        .read_list("https://example.test/list.txt")
        .unwrap()
        .is_none());
    assert!(store
        .list_meta("https://example.test/list.txt")
        .unwrap()
        .is_none());
}

fn config_round_trip_and_replace(store: &dyn Store) {
    let mut config = Config::default();
    config.dns.blocked_domains = vec!["example.com".into()];
    store.save_config(&config).unwrap();
    let loaded = store.load_config().unwrap().unwrap();
    assert_eq!(loaded.dns.blocked_domains, vec!["example.com".to_string()]);

    config.dns.blocked_domains = vec!["other.test".into()];
    store.save_config(&config).unwrap();
    let loaded = store.load_config().unwrap().unwrap();
    assert_eq!(loaded.dns.blocked_domains, vec!["other.test".to_string()]);
}

fn credentials_round_trip_and_revision(store: &dyn Store) {
    let before = store.credentials_revision().unwrap();
    let credentials = Credentials {
        password_hash: Some("$argon2id$example".into()),
        api_token_hash: Some("ab".repeat(32)),
    };
    store.save_credentials(&credentials).unwrap();
    let loaded = store.load_credentials().unwrap();
    assert_eq!(loaded.password_hash, credentials.password_hash);
    assert_eq!(loaded.api_token_hash, credentials.api_token_hash);
    let after = store.credentials_revision().unwrap();
    assert_ne!(before, after);

    store.save_credentials(&credentials).unwrap();
    let again = store.credentials_revision().unwrap();
    // FsStore hashes contents, so an identical rewrite may keep the same
    // revision. MemStore always increments. Either is acceptable here; a
    // changed body must change the revision.
    let _ = again;

    let changed = Credentials {
        password_hash: Some("$argon2id$changed".into()),
        api_token_hash: credentials.api_token_hash.clone(),
    };
    store.save_credentials(&changed).unwrap();
    assert_ne!(after, store.credentials_revision().unwrap());
}

fn ca_round_trip(store: &dyn Store) {
    let material = CaMaterial {
        cert_pem: "cert".into(),
        key_pem: "key".into(),
    };
    store.save_ca(&material).unwrap();
    assert_eq!(store.load_ca().unwrap().unwrap(), material);
}

fn list_write_read_meta_prune(store: &dyn Store) {
    let keep = "https://keep.example/list.txt";
    let drop = "https://drop.example/list.txt";
    store.write_list(keep, b"keep-body").unwrap();
    store.write_list(drop, b"drop-body").unwrap();
    assert_eq!(store.read_list(keep).unwrap().as_deref(), Some("keep-body"));
    let meta = store.list_meta(keep).unwrap().unwrap();
    assert_eq!(meta.bytes, 9);
    let removed = store.prune_lists(&[keep]).unwrap();
    assert_eq!(removed, 1);
    assert!(store.read_list(drop).unwrap().is_none());
    assert_eq!(store.read_list(keep).unwrap().as_deref(), Some("keep-body"));
}

#[test]
fn mem_store_satisfies_the_contract() {
    run_contract(&MemStore::new());
}

#[test]
fn fs_store_satisfies_the_contract() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsStore::open(dir.path()).unwrap();
    run_contract(&store);
}

#[test]
fn half_present_ca_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsStore::open(dir.path()).unwrap();
    store
        .save_ca(&CaMaterial {
            cert_pem: "cert".into(),
            key_pem: "key".into(),
        })
        .unwrap();
    std::fs::remove_file(dir.path().join("ca").join("bloxy-ca.key")).unwrap();
    let error = store.load_ca().unwrap_err();
    assert!(error.to_string().contains("bloxy-ca.key"));
    assert!(dir.path().join("ca").join("bloxy-ca.crt").exists());
}

#[test]
fn mem_store_half_present_ca_is_not_representable() {
    // MemStore stores the pair together, so a half-present CA cannot occur.
    let store = MemStore::new();
    store.set_ca_for_test(None);
    assert!(store.load_ca().unwrap().is_none());
}

#[cfg(unix)]
#[test]
fn secret_files_are_0600_from_creation() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let store = FsStore::open(dir.path()).unwrap();
    store
        .save_credentials(&Credentials {
            password_hash: Some("hash".into()),
            api_token_hash: None,
        })
        .unwrap();
    store
        .save_ca(&CaMaterial {
            cert_pem: "cert".into(),
            key_pem: "key".into(),
        })
        .unwrap();

    let auth_mode = std::fs::metadata(dir.path().join("admin-auth.json"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    let key_mode = std::fs::metadata(dir.path().join("ca").join("bloxy-ca.key"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    let ca_mode = std::fs::metadata(dir.path().join("ca"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(auth_mode, 0o600);
    assert_eq!(key_mode, 0o600);
    assert_eq!(ca_mode, 0o700);
}

#[test]
fn no_temp_file_remains_after_a_write() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsStore::open(dir.path()).unwrap();
    store.save_config(&Config::default()).unwrap();
    store
        .write_list("https://example.test/list.txt", b"body")
        .unwrap();
    for entry in walk(dir.path()) {
        let name = entry.file_name().unwrap().to_string_lossy();
        assert!(!name.ends_with(".tmp"), " leftover temp file {name}");
    }
}

#[test]
fn a_0_5_0_style_directory_loads() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("ca")).unwrap();
    std::fs::create_dir_all(dir.path().join("cache")).unwrap();
    std::fs::write(
        dir.path().join("config.json"),
        serde_json::to_vec_pretty(&Config::default()).unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("admin-auth.json"),
        r#"{"password_hash":"$argon2id$old","api_token_hash":null}"#,
    )
    .unwrap();
    std::fs::write(dir.path().join("ca").join("bloxy-ca.crt"), "cert").unwrap();
    std::fs::write(dir.path().join("ca").join("bloxy-ca.key"), "key").unwrap();

    let url = "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts";
    let cache_name = super::fs::cached_list_name(url);
    std::fs::write(
        dir.path().join("cache").join(cache_name),
        "0.0.0.0 ads.test\n",
    )
    .unwrap();

    let store = FsStore::open(dir.path()).unwrap();
    let config = store.load_config().unwrap().unwrap();
    assert_eq!(config.proxy.listen, Config::default().proxy.listen);
    let credentials = store.load_credentials().unwrap();
    assert_eq!(credentials.password_hash.as_deref(), Some("$argon2id$old"));
    let ca = store.load_ca().unwrap().unwrap();
    assert_eq!(ca.cert_pem, "cert");
    assert_eq!(
        store.read_list(url).unwrap().as_deref(),
        Some("0.0.0.0 ads.test\n")
    );
}

#[test]
fn bom_config_loads() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsStore::open(dir.path()).unwrap();
    std::fs::write(
        dir.path().join("config.json"),
        "\u{feff}{\"admin\":{\"listen\":\"127.0.0.1:9999\"}}",
    )
    .unwrap();
    let loaded = store.load_config().unwrap().unwrap();
    assert_eq!(loaded.admin.listen.port(), 9999);
}

fn walk(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path.clone());
            }
            out.push(path);
        }
    }
    out
}
