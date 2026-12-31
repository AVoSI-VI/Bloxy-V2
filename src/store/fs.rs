//! Disk store. File names match 0.5.0 so an existing data directory loads.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use time::OffsetDateTime;

use crate::auth::Credentials;
use crate::config::Config;
use crate::error::StoreError;

use super::{
    hash_revision, json_bytes, parse_config_bytes, parse_credentials_bytes, CaMaterial, ListMeta,
    Store,
};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Filesystem layout for everything the server persists.
#[derive(Debug, Clone)]
struct Paths {
    root: PathBuf,
}

impl Paths {
    fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn config(&self) -> PathBuf {
        self.root.join("config.json")
    }

    fn admin_auth(&self) -> PathBuf {
        self.root.join("admin-auth.json")
    }

    fn ca_dir(&self) -> PathBuf {
        self.root.join("ca")
    }

    fn ca_cert(&self) -> PathBuf {
        self.ca_dir().join("bloxy-ca.crt")
    }

    fn ca_key(&self) -> PathBuf {
        self.ca_dir().join("bloxy-ca.key")
    }

    fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    /// Cache filename for a list URL. Hashed because URLs contain characters
    /// that are not portable in filenames.
    fn cached_list(&self, url: &str) -> PathBuf {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in url.as_bytes() {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        self.cache_dir().join(format!("{hash:016x}.txt"))
    }
}

/// Reads a file the operator named on the command line. The only `std::fs`
/// read outside the store's own paths.
pub fn read_file(path: &Path) -> Result<Vec<u8>, StoreError> {
    fs::read(path).map_err(Into::into)
}

/// Disk-backed [`Store`].
pub struct FsStore {
    paths: Paths,
}

impl FsStore {
    /// Creates the data directory, removes stale temp files, and tightens
    /// secret file modes.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let store = Self {
            paths: Paths::new(root.into()),
        };
        store.ensure_dirs()?;
        store.remove_stale_temps()?;
        store.tighten_secrets()?;
        Ok(store)
    }

    fn ensure_dirs(&self) -> Result<(), StoreError> {
        create_dir(&self.paths.root, false)?;
        create_dir(&self.paths.ca_dir(), true)?;
        create_dir(&self.paths.cache_dir(), false)?;
        Ok(())
    }

    fn remove_stale_temps(&self) -> Result<(), StoreError> {
        for dir in [
            self.paths.root.clone(),
            self.paths.ca_dir(),
            self.paths.cache_dir(),
        ] {
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.ends_with(".tmp") {
                    let _ = fs::remove_file(&path);
                }
            }
        }
        Ok(())
    }

    fn tighten_secrets(&self) -> Result<(), StoreError> {
        tighten_file(&self.paths.admin_auth(), 0o600)?;
        tighten_file(&self.paths.ca_key(), 0o600)?;
        tighten_dir(&self.paths.ca_dir(), 0o700)?;
        Ok(())
    }

    /// The only function that writes a file: unique temp name, optional 0600
    /// at creation, `sync_all`, rename.
    fn write_atomic(&self, path: &Path, bytes: &[u8], secret: bool) -> Result<(), StoreError> {
        if let Some(parent) = path.parent() {
            create_dir(parent, secret && parent == self.paths.ca_dir())?;
        }
        let tmp = temp_path(path);
        write_new(&tmp, bytes, secret)?;
        fs::rename(&tmp, path).map_err(|error| {
            let _ = fs::remove_file(&tmp);
            StoreError::new(format!("renaming {}: {error}", path.display()))
        })?;
        Ok(())
    }
}

impl Store for FsStore {
    fn load_config(&self) -> Result<Option<Config>, StoreError> {
        match fs::read(self.paths.config()) {
            Ok(bytes) => parse_config_bytes(&bytes).map(Some),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(StoreError::new(format!(
                "reading config {}: {error}",
                self.paths.config().display()
            ))),
        }
    }

    fn save_config(&self, config: &Config) -> Result<(), StoreError> {
        self.write_atomic(&self.paths.config(), &json_bytes(config)?, false)
    }

    fn load_credentials(&self) -> Result<Credentials, StoreError> {
        match fs::read(self.paths.admin_auth()) {
            Ok(bytes) => parse_credentials_bytes(&bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(Credentials::default())
            }
            Err(error) => Err(StoreError::new(format!(
                "reading {}: {error}",
                self.paths.admin_auth().display()
            ))),
        }
    }

    fn save_credentials(&self, credentials: &Credentials) -> Result<(), StoreError> {
        self.write_atomic(&self.paths.admin_auth(), &json_bytes(credentials)?, true)
    }

    fn credentials_revision(&self) -> Result<u64, StoreError> {
        match fs::read(self.paths.admin_auth()) {
            Ok(bytes) => Ok(hash_revision(&bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(error) => Err(error.into()),
        }
    }

    fn load_ca(&self) -> Result<Option<CaMaterial>, StoreError> {
        let cert = self.paths.ca_cert();
        let key = self.paths.ca_key();
        let cert_exists = cert.exists();
        let key_exists = key.exists();
        match (cert_exists, key_exists) {
            (false, false) => Ok(None),
            (true, true) => {
                let cert_pem = fs::read_to_string(&cert).map_err(|error| {
                    StoreError::new(format!(
                        "reading CA certificate {}: {error}",
                        cert.display()
                    ))
                })?;
                let key_pem = fs::read_to_string(&key).map_err(|error| {
                    StoreError::new(format!("reading CA key {}: {error}", key.display()))
                })?;
                Ok(Some(CaMaterial { cert_pem, key_pem }))
            }
            (true, false) => Err(StoreError::new(format!(
                "CA is incomplete: {} is missing",
                key.display()
            ))),
            (false, true) => Err(StoreError::new(format!(
                "CA is incomplete: {} is missing",
                cert.display()
            ))),
        }
    }

    fn save_ca(&self, material: &CaMaterial) -> Result<(), StoreError> {
        self.write_atomic(&self.paths.ca_cert(), material.cert_pem.as_bytes(), false)?;
        self.write_atomic(&self.paths.ca_key(), material.key_pem.as_bytes(), true)?;
        Ok(())
    }

    fn read_list(&self, url: &str) -> Result<Option<String>, StoreError> {
        match fs::read_to_string(self.paths.cached_list(url)) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn write_list(&self, url: &str, body: &[u8]) -> Result<(), StoreError> {
        self.write_atomic(&self.paths.cached_list(url), body, false)
    }

    fn list_meta(&self, url: &str) -> Result<Option<ListMeta>, StoreError> {
        match fs::metadata(self.paths.cached_list(url)) {
            Ok(meta) => {
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                Ok(Some(ListMeta {
                    bytes: meta.len(),
                    modified: OffsetDateTime::from(modified),
                }))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn prune_lists(&self, keep: &[&str]) -> Result<usize, StoreError> {
        let keep: std::collections::HashSet<PathBuf> =
            keep.iter().map(|url| self.paths.cached_list(url)).collect();
        let entries = match fs::read_dir(self.paths.cache_dir()) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(error.into()),
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("txt") && !keep.contains(&path)
            {
                fs::remove_file(&path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    fn describe(&self) -> String {
        self.paths.root.display().to_string()
    }
}

fn temp_path(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()))
}

fn write_new(path: &Path, bytes: &[u8], secret: bool) -> Result<(), StoreError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        if secret {
            options.mode(0o600);
        }
    }
    #[cfg(not(unix))]
    let _ = secret;
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

fn create_dir(path: &Path, private: bool) -> Result<(), StoreError> {
    if path.exists() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        if private {
            builder.mode(0o700);
        }
        builder.create(path)?;
    }
    #[cfg(not(unix))]
    {
        let _ = private;
        fs::create_dir_all(path)?;
    }
    Ok(())
}

fn tighten_file(path: &Path, mode: u32) -> Result<(), StoreError> {
    if !path.exists() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    Ok(())
}

fn tighten_dir(path: &Path, mode: u32) -> Result<(), StoreError> {
    tighten_file(path, mode)
}

#[cfg(test)]
pub(crate) fn cached_list_name(url: &str) -> String {
    let paths = Paths::new(PathBuf::from("data"));
    paths
        .cached_list(url)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod hash_tests {
    use super::*;

    #[test]
    fn cached_list_paths_are_stable_and_distinct() {
        assert_eq!(
            cached_list_name("https://a.example/list.txt"),
            cached_list_name("https://a.example/list.txt")
        );
        assert_ne!(
            cached_list_name("https://a.example/list.txt"),
            cached_list_name("https://b.example/list.txt")
        );
    }
}
