//! Device render disk caching and asynchronous CDN lookup.

pub mod parse;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::future::join_all;
use reqwest::Client;

use crate::catalog::default_device_cache_path;
use crate::meta::user_agent;
pub use parse::{
    DeviceRenderIndex, RenderVariant, clean_model_code, model_family_key, normalize_render_url,
    parse_finder_render_variants, render_cache_key, select_render_url,
};
use parse::{push_variant, select_exact_color_url};

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const RENDER_INDEX_VERSION: u32 = 3;
const RENDER_INDEX_TTL_SECS: u64 = 86_400;

const FINDER_SOURCES: &[(&str, &str)] = &[
    ("in", "01010000"),
    ("id", "01010000"),
    ("us", "01010000"),
    ("uk", "01010000"),
    ("uk", "01020000"),
    ("in", "01020000"),
];

/// Returns the per-user directory holding cached render PNGs and the URL index.
pub fn default_render_cache_dir() -> PathBuf {
    default_device_cache_path()
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.join("renders"))
        .unwrap_or_else(|| PathBuf::from("renders"))
}

/// Computes the local PNG path for caching `model` and optional `color_code`.
pub fn cached_render_png_path(cache_dir: &Path, model: &str, color_code: Option<&str>) -> PathBuf {
    let key = render_cache_key(model, color_code);
    let safe: String = key
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let name = if safe.is_empty() { "device" } else { &safe };
    cache_dir.join(format!("{name}_264.png"))
}

/// Removes the cached render URL index so the next lookup refreshes it.
pub fn clear_render_index_cache(cache_dir: &Path) {
    let _ = std::fs::remove_file(cache_dir.join("render_index.json"));
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn runtime_random_seed(model: &str) -> u64 {
    let mut hash = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::from(d.subsec_nanos()) ^ d.as_secs())
        .unwrap_or(0x517c_c1b7_2722_0a95);
    for b in model.bytes() {
        hash = hash
            .wrapping_mul(1_099_511_628_211)
            .wrapping_add(u64::from(b));
    }
    hash ^ (hash >> 17)
}

fn load_render_index(path: &Path) -> Option<DeviceRenderIndex> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save_bytes_atomic(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
        && std::fs::create_dir_all(parent).is_err()
    {
        return;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("cache.tmp");
    let tmp_path = path.with_file_name(format!("{file_name}.tmp"));
    if std::fs::write(&tmp_path, bytes).is_ok() {
        let _ = std::fs::rename(&tmp_path, path);
    }
}

fn resolve_url_from_index(
    index: &DeviceRenderIndex,
    exact: &str,
    family: &str,
    color_code: Option<&str>,
    seed: u64,
) -> Option<String> {
    let exact_vars = index.variants.get(exact).map(Vec::as_slice);
    let family_vars = index.variants.get(family).map(Vec::as_slice);

    if let Some(cc) = color_code.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(url) = exact_vars.and_then(|v| select_exact_color_url(v, cc)) {
            return Some(url);
        }
        if let Some(url) = family_vars.and_then(|v| select_exact_color_url(v, cc)) {
            return Some(url);
        }
    }
    exact_vars
        .and_then(|v| select_render_url(v, color_code, seed))
        .or_else(|| family_vars.and_then(|v| select_render_url(v, color_code, seed)))
}

async fn refresh_render_index(client: &Client, index_path: &Path, now: u64) -> DeviceRenderIndex {
    let fetches = FINDER_SOURCES.iter().map(|&(site, cat)| {
        let url = format!(
            "https://searchapi.samsung.com/v6/front/b2c/product/finder/newhybris\
             ?type={cat}&siteCode={site}&start=1&num=150&sort=recommended\
             &onlyFilterInfoYN=N&keySummaryYN=N"
        );
        let http = client.clone();
        async move {
            let resp = http.get(url).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let text = resp.text().await.ok()?;
            Some(parse_finder_render_variants(&text))
        }
    });

    let mut merged: HashMap<String, Vec<RenderVariant>> = HashMap::new();
    for map in join_all(fetches).await.into_iter().flatten() {
        for (k, vars) in map {
            for v in vars {
                push_variant(&mut merged, k.clone(), v);
            }
        }
    }

    let index = DeviceRenderIndex {
        version: RENDER_INDEX_VERSION,
        synced_at_unix: now,
        variants: merged,
    };
    if !index.variants.is_empty()
        && let Ok(json) = serde_json::to_vec(&index)
    {
        save_bytes_atomic(index_path, &json);
    }
    index
}

/// Loads a cached PNG render for `model` and optional `color_code`, fetching on cache miss.
pub async fn fetch_or_load_device_render_png(
    model: &str,
    color_code: Option<&str>,
    cache_dir: &Path,
) -> Option<Vec<u8>> {
    let exact = clean_model_code(model);
    let family = model_family_key(&exact);
    if exact.is_empty() {
        return None;
    }

    let png_path = cached_render_png_path(cache_dir, &exact, color_code);
    if let Ok(bytes) = std::fs::read(&png_path)
        && bytes.starts_with(PNG_MAGIC)
    {
        return Some(bytes);
    }

    let seed = runtime_random_seed(&exact);
    let index_path = cache_dir.join("render_index.json");
    let mut index = load_render_index(&index_path)
        .filter(|idx| idx.version == RENDER_INDEX_VERSION)
        .unwrap_or_default();
    let mut resolved_url = resolve_url_from_index(&index, &exact, &family, color_code, seed);

    let client = Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(user_agent())
        .build()
        .ok()?;

    let now = now_unix_secs();
    let stale = index.variants.is_empty()
        || now.saturating_sub(index.synced_at_unix) >= RENDER_INDEX_TTL_SECS;
    if resolved_url.is_none() && stale {
        index = refresh_render_index(&client, &index_path, now).await;
        resolved_url = resolve_url_from_index(&index, &exact, &family, color_code, seed);
    }

    let resp = client.get(resolved_url?).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?.to_vec();
    if !bytes.starts_with(PNG_MAGIC) {
        return None;
    }
    save_bytes_atomic(&png_path, &bytes);
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_cached_render_png_paths() {
        let p_color = cached_render_png_path(Path::new("cache"), "SM-S921B", Some("ZK"));
        let p_plain = cached_render_png_path(Path::new("cache"), "SM-S921B", None);
        assert!(p_color.ends_with("SM-S921_ZK_264.png"));
        assert!(p_plain.ends_with("SM-S921_264.png"));
    }
}
