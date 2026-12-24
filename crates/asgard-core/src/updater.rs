//! GitHub Releases update checker and semantic version comparison.

use std::time::Duration;

use reqwest::StatusCode;
use serde::Deserialize;

use crate::error::{AsgardError, Result};
use crate::meta::{GITHUB_LATEST_RELEASE_API, GITHUB_RELEASES_URL, user_agent};

/// Result of checking GitHub Releases for a newer version of Asgard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppUpdateInfo {
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseResponse {
    tag_name: String,
    html_url: Option<String>,
}

fn split_semver(version: &str) -> (Vec<u64>, bool) {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, is_prerelease) = match without_build.split_once('-') {
        Some((c, _)) => (c, true),
        None => (without_build, false),
    };
    let parts = core
        .split('.')
        .map(|p| p.trim().parse::<u64>().unwrap_or(0))
        .collect();
    (parts, is_prerelease)
}

/// Returns `true` when `candidate` is strictly newer than `current`.
pub fn is_semver_newer(current: &str, candidate: &str) -> bool {
    let (cur_parts, cur_pre) = split_semver(current);
    let (cand_parts, cand_pre) = split_semver(candidate);
    let len = cur_parts.len().max(cand_parts.len()).max(3);

    for i in 0..len {
        let c = cur_parts.get(i).copied().unwrap_or(0);
        let n = cand_parts.get(i).copied().unwrap_or(0);
        if n > c {
            return true;
        }
        if n < c {
            return false;
        }
    }
    cur_pre && !cand_pre
}

/// Queries GitHub Releases for the latest published version.
///
/// Returns `update_available = false` when no release has been published yet (`404`).
pub async fn check_app_update(current_version: &str) -> Result<AppUpdateInfo> {
    let clean_current = current_version.trim().trim_start_matches(['v', 'V']);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(user_agent())
        .build()?;

    let resp = client
        .get(GITHUB_LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?;

    if resp.status() == StatusCode::NOT_FOUND {
        return Ok(AppUpdateInfo {
            latest_version: clean_current.to_owned(),
            update_available: false,
            release_url: GITHUB_RELEASES_URL.to_owned(),
        });
    }
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let body: String = resp
            .text()
            .await
            .unwrap_or_default()
            .chars()
            .take(160)
            .collect();
        return Err(AsgardError::HttpStatus { status, body });
    }

    let release: GithubReleaseResponse = serde_json::from_str(&resp.text().await?)?;
    let latest = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    let release_url = release
        .html_url
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| GITHUB_RELEASES_URL.to_owned());

    Ok(AppUpdateInfo {
        update_available: is_semver_newer(clean_current, &latest),
        latest_version: latest,
        release_url,
    })
}

#[cfg(test)]
mod tests {
    use super::is_semver_newer;

    #[test]
    fn compares_semver_versions() {
        assert!(!is_semver_newer("0.1.0", "0.1.0"));
        assert!(!is_semver_newer("0.1.0", "v0.1.0"));
        assert!(is_semver_newer("0.1.0", "v0.1.1"));
        assert!(is_semver_newer("0.1.0", "0.2.0"));
        assert!(is_semver_newer("0.1.0", "1.0"));
        assert!(!is_semver_newer("1.0.0", "0.9.9"));
        assert!(is_semver_newer("0.1.0-beta.1", "0.1.0"));
        assert!(!is_semver_newer("0.1.0", "0.1.0-beta.1"));
    }
}
