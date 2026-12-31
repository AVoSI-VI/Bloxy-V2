//! `!#include` expansion for downloaded filter lists.

use std::collections::HashSet;

use anyhow::{bail, Context};
use url::Url;

use crate::config::{LimitsConfig, MAX_INCLUDES};
use crate::net_guard::NetPolicy;

use crate::lists::download_text;

/// Splices every allowed `!#include` into `text`. Nested includes are followed.
/// A refused path is left as a comment. A failed fetch fails the whole list.
pub async fn splice_includes(
    http: &reqwest::Client,
    root_url: &Url,
    text: String,
    limits: &LimitsConfig,
    policy: &NetPolicy,
) -> anyhow::Result<String> {
    let root_dir = directory_of(root_url);
    let mut seen = HashSet::new();
    seen.insert(root_url.as_str().to_string());
    let mut fetched = 0usize;
    let mut ctx = SpliceCtx {
        http,
        root: root_url,
        root_dir: &root_dir,
        limits,
        policy,
        seen: &mut seen,
        fetched: &mut fetched,
    };
    let spliced = splice_one(&mut ctx, root_url, text).await?;
    anyhow::ensure!(
        spliced.len() as u64 <= limits.list_max_bytes,
        "spliced list is over the {} byte limit",
        limits.list_max_bytes
    );
    Ok(spliced)
}

fn directory_of(url: &Url) -> String {
    let path = url.path();
    match path.rfind('/') {
        Some(index) => path[..=index].to_string(),
        None => "/".to_string(),
    }
}

fn include_spec(line: &str) -> Option<&str> {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    let rest = line.strip_prefix("!#include")?;
    if !rest.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    rest.split_whitespace().next()
}

/// Resolve `spec` against `parent`. `None` means the path is refused and the
/// directive should stay as a comment.
pub fn resolve_include(parent: &Url, root: &Url, root_dir: &str, spec: &str) -> Option<Url> {
    if spec.contains("..") {
        return None;
    }
    if Url::parse(spec).is_ok() {
        return None;
    }
    let joined = parent.join(spec).ok()?;
    if joined.scheme() != root.scheme() || joined.host_str() != root.host_str() {
        return None;
    }
    if !joined.path().starts_with(root_dir) {
        return None;
    }
    Some(joined)
}

struct SpliceCtx<'a> {
    http: &'a reqwest::Client,
    root: &'a Url,
    root_dir: &'a str,
    limits: &'a LimitsConfig,
    policy: &'a NetPolicy,
    seen: &'a mut HashSet<String>,
    fetched: &'a mut usize,
}

async fn splice_one(ctx: &mut SpliceCtx<'_>, parent: &Url, text: String) -> anyhow::Result<String> {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let Some(spec) = include_spec(line) else {
            out.push_str(line);
            continue;
        };
        let Some(include_url) = resolve_include(parent, ctx.root, ctx.root_dir, spec) else {
            out.push_str(line);
            continue;
        };
        if !ctx.seen.insert(include_url.as_str().to_string()) {
            continue;
        }
        *ctx.fetched += 1;
        if *ctx.fetched > MAX_INCLUDES {
            bail!("list has more than {MAX_INCLUDES} includes");
        }
        let body = download_text(ctx.http, include_url.as_str(), ctx.limits, ctx.policy)
            .await
            .with_context(|| format!("include {include_url}"))?;
        let nested = Box::pin(splice_one(ctx, &include_url, body)).await?;
        out.push_str(&nested);
        if !nested.is_empty() && !nested.ends_with('\n') {
            out.push('\n');
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_accepts_same_directory_and_subdirectory() {
        let root = Url::parse("https://lists.example/filters/filters.txt").unwrap();
        let dir = directory_of(&root);
        assert_eq!(
            resolve_include(&root, &root, &dir, "filters-general.txt")
                .unwrap()
                .as_str(),
            "https://lists.example/filters/filters-general.txt"
        );
        assert_eq!(
            resolve_include(&root, &root, &dir, "ubo/extra.txt")
                .unwrap()
                .as_str(),
            "https://lists.example/filters/ubo/extra.txt"
        );
    }

    #[test]
    fn resolve_refuses_parent_absolute_and_other_host() {
        let root = Url::parse("https://lists.example/filters/filters.txt").unwrap();
        let dir = directory_of(&root);
        assert!(resolve_include(&root, &root, &dir, "../secret.txt").is_none());
        assert!(resolve_include(&root, &root, &dir, "https://evil.example/x.txt").is_none());
        assert!(resolve_include(&root, &root, &dir, "/other/x.txt").is_none());
    }
}
