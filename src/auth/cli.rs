//! `--set-admin-password` and `--new-api-token`. These never build `AppState`.

use std::io::IsTerminal;

use anyhow::{Context, Result};

use crate::store::Store;

use super::{issue_token, set_password as store_password};

#[cfg(test)]
use super::{token_matches, verify_password};

/// Prompts (or reads one stdin line), stores the password, and leaves any
/// existing API token in place.
pub fn set_password(store: &dyn Store) -> Result<()> {
    let password = read_new_password()?;
    store_password(store, &password)?;
    eprintln!("admin password saved");
    Ok(())
}

/// Prints a fresh token on stdout. The previous token stops working.
pub fn new_token(store: &dyn Store) -> Result<()> {
    let token = issue_token(store)?;
    println!("{token}");
    eprintln!("this token will not be shown again");
    Ok(())
}

fn read_new_password() -> Result<String> {
    let password = if std::io::stdin().is_terminal() {
        let first =
            rpassword::prompt_password("New admin password: ").context("reading the password")?;
        let second = rpassword::prompt_password("Confirm admin password: ")
            .context("reading the password confirmation")?;
        if first != second {
            anyhow::bail!("passwords do not match");
        }
        first
    } else {
        // `echo pw | bloxy --set-admin-password` has no second line to confirm.
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .context("reading the password from stdin")?;
        line.trim_end_matches(['\r', '\n']).to_string()
    };
    Ok(password)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{issue_token, set_password};
    use crate::store::{MemStore, Store};

    #[test]
    fn storing_a_password_keeps_the_existing_token() {
        let store = MemStore::new();
        let token = issue_token(&store).unwrap();

        set_password(&store, "long-enough").unwrap();

        let loaded = store.load_credentials().unwrap();
        assert!(verify_password(
            loaded.password_hash.as_deref().unwrap(),
            "long-enough"
        ));
        assert!(token_matches(
            loaded.api_token_hash.as_deref().unwrap(),
            &token
        ));
    }

    #[test]
    fn a_short_password_is_rejected() {
        let store = MemStore::new();
        let error = set_password(&store, "short").unwrap_err();
        assert!(error.to_string().contains("at least 8"));
        assert!(store.load_credentials().unwrap().password_hash.is_none());
    }

    #[test]
    fn a_new_token_replaces_the_previous_one() {
        let store = MemStore::new();
        let first = issue_token(&store).unwrap();
        let second = issue_token(&store).unwrap();

        let loaded = store.load_credentials().unwrap();
        let hash = loaded.api_token_hash.unwrap();
        assert!(!token_matches(&hash, &first));
        assert!(token_matches(&hash, &second));
    }
}
