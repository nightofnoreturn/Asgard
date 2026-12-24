//! Product finder JSON parsing and render URL normalization/selection.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::device::extract_color_code_from_product_code;

/// Single retail or edition render candidate indexed from the product catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderVariant {
    #[serde(default)]
    pub color_code: Option<String>,
    #[serde(default)]
    pub edition_rank: u8,
    pub url: String,
}

/// Cached mapping from model codes/families to CDN render variants.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeviceRenderIndex {
    #[serde(default)]
    pub version: u32,
    pub synced_at_unix: u64,
    pub variants: HashMap<String, Vec<RenderVariant>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FinderEnvelope {
    response: Option<FinderResponse>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FinderResponse {
    #[serde(rename = "resultData")]
    result_data: Option<FinderResultData>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FinderResultData {
    #[serde(rename = "productList")]
    product_list: Vec<FinderProduct>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FinderProduct {
    #[serde(rename = "fmyMarketingName")]
    fmy_marketing_name: Option<String>,
    #[serde(rename = "modelList")]
    model_list: Vec<FinderModel>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FinderModel {
    #[serde(rename = "modelCode")]
    model_code: Option<String>,
    #[serde(rename = "modelName")]
    model_name: Option<String>,
    #[serde(rename = "thumbUrl")]
    thumb_url: Option<String>,
    #[serde(rename = "largeUrl")]
    large_url: Option<String>,
}

/// Strips `/DS`-style suffixes and normalizes a model code to uppercase.
pub fn clean_model_code(model: &str) -> String {
    model
        .trim()
        .split('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase()
}

/// Collapses regional suffixes into a shared 7-character family key (e.g. `SM-S921`).
pub fn model_family_key(model: &str) -> String {
    let clean = clean_model_code(model);
    if clean.starts_with("SM-") && clean.len() >= 7 && clean.is_ascii() {
        clean[..7].to_owned()
    } else {
        clean
    }
}

/// Builds the cache key combining model family and optional 2-letter color code.
pub fn render_cache_key(model: &str, color_code: Option<&str>) -> String {
    let family = model_family_key(model);
    let clean_color = color_code
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase);
    match clean_color {
        Some(cc) if !family.is_empty() => format!("{family}_{cc}"),
        _ => family,
    }
}

/// Normalizes CDN render URLs to HTTPS thumbnail requests (`?$264_264_PNG$`).
pub fn normalize_render_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let with_scheme = if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        trimmed.to_owned()
    };
    if !with_scheme.starts_with("https://") && !with_scheme.starts_with("http://") {
        return None;
    }
    if with_scheme.contains('?') {
        Some(with_scheme)
    } else {
        Some(format!("{with_scheme}?$264_264_PNG$"))
    }
}

fn edition_rank(name: &str) -> u8 {
    let lower = name.to_ascii_lowercase();
    if lower.contains("re-newed") || lower.contains("renewed") {
        2
    } else if lower.contains("online exclusive") || lower.contains("samsung.com only") {
        1
    } else {
        0
    }
}

pub(crate) fn push_variant(
    map: &mut HashMap<String, Vec<RenderVariant>>,
    key: String,
    variant: RenderVariant,
) {
    if key.is_empty() {
        return;
    }
    let list = map.entry(key).or_default();
    if let Some(existing) = list.iter_mut().find(|v| v.url == variant.url) {
        if variant.edition_rank < existing.edition_rank {
            existing.edition_rank = variant.edition_rank;
        }
        if existing.color_code.is_none() {
            existing.color_code = variant.color_code;
        }
        return;
    }
    list.push(variant);
}

/// Extracts render variants keyed by exact model and shared family key from finder JSON.
pub fn parse_finder_render_variants(json_text: &str) -> HashMap<String, Vec<RenderVariant>> {
    let Ok(parsed) = serde_json::from_str::<FinderEnvelope>(json_text) else {
        return HashMap::new();
    };
    let products = parsed
        .response
        .and_then(|r| r.result_data)
        .map(|d| d.product_list)
        .unwrap_or_default();

    let mut out: HashMap<String, Vec<RenderVariant>> = HashMap::new();
    for prod in products {
        let ed_rank = edition_rank(prod.fmy_marketing_name.as_deref().unwrap_or(""));
        for m in prod.model_list {
            let raw_url = m
                .thumb_url
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| m.large_url.as_deref().filter(|s| !s.trim().is_empty()));
            let Some(url) = raw_url.and_then(normalize_render_url) else {
                continue;
            };
            let raw_model = m
                .model_name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| m.model_code.as_deref().filter(|s| !s.trim().is_empty()));
            let Some(raw_model) = raw_model else {
                continue;
            };
            let exact = clean_model_code(raw_model);
            let family = model_family_key(&exact);
            let color_code = m
                .model_code
                .as_deref()
                .and_then(|sku| extract_color_code_from_product_code(&exact, sku));
            let variant = RenderVariant {
                color_code,
                edition_rank: ed_rank,
                url,
            };
            push_variant(&mut out, exact, variant.clone());
            push_variant(&mut out, family, variant);
        }
    }
    out
}

pub(crate) fn select_exact_color_url(
    variants: &[RenderVariant],
    preferred_color_code: &str,
) -> Option<String> {
    let target = preferred_color_code.trim();
    if target.is_empty() {
        return None;
    }
    variants
        .iter()
        .filter(|v| {
            v.color_code
                .as_deref()
                .is_some_and(|cc| cc.eq_ignore_ascii_case(target))
        })
        .min_by_key(|v| v.edition_rank)
        .map(|v| v.url.clone())
}

/// Selects an exact color match when present, or picks a lowest-edition-rank variant.
pub fn select_render_url(
    variants: &[RenderVariant],
    preferred_color_code: Option<&str>,
    random_seed: u64,
) -> Option<String> {
    if let Some(color_match) =
        preferred_color_code.and_then(|cc| select_exact_color_url(variants, cc))
    {
        return Some(color_match);
    }
    let min_rank = variants.iter().map(|v| v.edition_rank).min()?;
    let candidates: Vec<&RenderVariant> = variants
        .iter()
        .filter(|v| v.edition_rank == min_rank)
        .collect();
    if candidates.is_empty() {
        return None;
    }
    Some(
        candidates[(random_seed as usize) % candidates.len()]
            .url
            .clone(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_model_keys_and_urls() {
        assert_eq!(clean_model_code("sm-s921b/ds"), "SM-S921B");
        assert_eq!(model_family_key("SM-S921B/DS"), "SM-S921");
        assert_eq!(render_cache_key("SM-S921B", Some("zk")), "SM-S921_ZK");
        assert_eq!(render_cache_key("SM-S921B", None), "SM-S921");
        assert_eq!(
            normalize_render_url("//images.samsung.com/p6pim/id/s24-thumb").as_deref(),
            Some("https://images.samsung.com/p6pim/id/s24-thumb?$264_264_PNG$")
        );
    }

    #[test]
    fn matches_factory_color_and_prefers_retail_tier() {
        let json = r#"{
          "response": { "resultData": { "productList": [
            {
              "fmyMarketingName": "Galaxy S24 Certified Re-Newed",
              "modelList": [{
                "modelCode": "SM5S921BZKDEUB",
                "modelName": "SM-S921B/DS",
                "thumbUrl": "//images.samsung.com/renewed-black"
              }]
            },
            {
              "fmyMarketingName": "Galaxy S24",
              "modelList": [
                {
                  "modelCode": "SM-S921BZYQXID",
                  "modelName": "SM-S921B/DS",
                  "thumbUrl": "//images.samsung.com/yellow-s24"
                },
                {
                  "modelCode": "SM-S921BZKCXID",
                  "modelName": "SM-S921B/DS",
                  "thumbUrl": "//images.samsung.com/black-s24"
                }
              ]
            }
          ]}}
        }"#;
        let map = parse_finder_render_variants(json);
        let variants = map.get("SM-S921B").expect("SM-S921B variants present");
        assert_eq!(
            select_render_url(variants, Some("ZK"), 0).as_deref(),
            Some("https://images.samsung.com/black-s24?$264_264_PNG$")
        );
        let rand0 = select_render_url(variants, None, 0).expect("seed 0");
        let rand1 = select_render_url(variants, None, 1).expect("seed 1");
        assert_ne!(rand0, rand1);
        assert!(!rand0.contains("renewed"));
    }
}
