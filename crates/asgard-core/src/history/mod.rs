//! Firmware history fetching, build metadata, and changelog association.

pub mod build;
pub mod parse;

use std::collections::{HashMap, HashSet};

use reqwest::Client;
use serde::{Deserialize, Serialize};

pub use build::{
    DecodedBuildCode, FirmwareUpdateType, extract_one_ui_version_from_notes,
    fallback_csc_for_model, is_build_newer,
};
use build::build_from_fw;
use parse::DOC_DOMAIN;
pub use parse::{Changelog, ChangelogLang, parse_changelog_doc_url, parse_changelogs_html};

use crate::error::{AsgardError, Result};
use crate::fus::{FusClient, FusMode};
use crate::xml::SmartBinaryInfo;

/// A historical or latest downloadable firmware entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryItem {
    pub firmware: String,
    pub build: String,
    pub date: Option<String>,
    pub android_version: Option<String>,
    #[serde(default)]
    pub one_ui_version: Option<String>,
    pub changelog: Option<Changelog>,
}

impl HistoryItem {
    pub fn decoded_build(&self) -> Option<DecodedBuildCode> {
        DecodedBuildCode::decode(&self.build)
    }
}

/// Combined firmware history and changelog result for a model/region pair.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryResult {
    pub model: String,
    pub region: String,
    pub items: Vec<HistoryItem>,
    pub changelogs: Vec<Changelog>,
    pub source: String,
}

/// Returns the latest entry in `history` if it is newer than `installed_build`.
pub fn has_newer_build_in_history<'a>(
    history: &'a HistoryResult,
    installed_build: &str,
) -> Option<&'a HistoryItem> {
    let installed = build_from_fw(installed_build).to_ascii_uppercase();
    if installed.is_empty() {
        return None;
    }
    let latest = history.items.first()?;
    if latest.build.eq_ignore_ascii_case(&installed) {
        return None;
    }
    if history
        .items
        .iter()
        .skip(1)
        .any(|item| item.build.eq_ignore_ascii_case(&installed))
    {
        return Some(latest);
    }
    is_build_newer(&latest.build, &installed).then_some(latest)
}

/// Propagates numbered `One UI X` labels forward chronologically across history entries.
pub fn propagate_one_ui_versions(items: &mut [HistoryItem], changelogs: &[Changelog]) {
    let mut cl_versions: HashMap<String, String> = HashMap::with_capacity(changelogs.len());
    let mut current: Option<String> = None;
    for cl in changelogs.iter().rev() {
        if let Some(ver) = cl
            .notes
            .as_deref()
            .and_then(extract_one_ui_version_from_notes)
        {
            current = Some(ver);
        }
        if let Some(ref ver) = current {
            cl_versions.insert(cl.firmware.clone(), ver.clone());
        }
    }

    let mut active: Option<String> = None;
    for item in items.iter_mut().rev() {
        let explicit = item
            .changelog
            .as_ref()
            .and_then(|c| c.notes.as_deref())
            .and_then(extract_one_ui_version_from_notes)
            .or_else(|| cl_versions.get(&item.build).cloned());
        if let Some(ver) = explicit {
            active = Some(ver);
        }
        item.one_ui_version = active.clone();
    }
}

fn items_from_smart_history(
    smart_history: Vec<SmartBinaryInfo>,
    changelog_map: &HashMap<String, Changelog>,
) -> Vec<HistoryItem> {
    smart_history
        .into_iter()
        .rev()
        .filter(|info| !info.sw_version.trim().is_empty())
        .map(|info| {
            let build = build_from_fw(&info.sw_version);
            let cl = changelog_map.get(&build).cloned();
            let date = info
                .open_date
                .filter(|s| !s.trim().is_empty())
                .map(|d| d.split(' ').next().unwrap_or(&d).replace('/', "-"))
                .or_else(|| cl.as_ref().and_then(|c| c.rel_date.clone()));
            let android_version = info
                .os_name
                .filter(|s| !s.trim().is_empty())
                .or_else(|| cl.as_ref().and_then(|c| c.android_ver.clone()));
            HistoryItem {
                firmware: info.sw_version,
                build,
                date,
                android_version,
                one_ui_version: None,
                changelog: cl,
            }
        })
        .collect()
}

fn items_from_version_xml(
    xml: &str,
    changelog_map: &HashMap<String, Changelog>,
) -> Vec<HistoryItem> {
    let mut items = parse::parse_version_xml_history(xml);
    for item in &mut items {
        if let Some(cl) = changelog_map.get(&item.build) {
            if item.date.is_none() {
                item.date = cl.rel_date.clone();
            }
            if item.android_version.is_none() {
                item.android_version = cl.android_ver.clone();
            }
            item.changelog = Some(cl.clone());
        }
    }
    items
}

async fn fetch_changelogs(
    http: &Client,
    model: &str,
    region: &str,
    lang: ChangelogLang,
) -> Option<Vec<Changelog>> {
    let outer_url = format!("{DOC_DOMAIN}:443/{model}/{region}/doc.html");
    let outer_resp = http.get(outer_url).send().await.ok()?;
    if !outer_resp.status().is_success() {
        return None;
    }
    let outer_html = String::from_utf8_lossy(&outer_resp.bytes().await.ok()?).into_owned();
    let iframe_url = parse_changelog_doc_url(&outer_html, lang)?;
    let inner_resp = http.get(iframe_url).send().await.ok()?;
    if !inner_resp.status().is_success() {
        return None;
    }
    let inner_html = String::from_utf8_lossy(&inner_resp.bytes().await.ok()?).into_owned();
    Some(parse_changelogs_html(&inner_html))
}

/// Fetches firmware history (`SmartHistory.do` with `version.xml` fallback) and changelogs.
pub async fn fetch_firmware_history(
    model: &str,
    region: &str,
    lang: ChangelogLang,
) -> Result<HistoryResult> {
    let model = model.trim().to_ascii_uppercase();
    let region = region.trim().to_ascii_uppercase();
    let mut fus = FusClient::new(FusMode::Modern)?;

    let smart_history = fus
        .fetch_smart_history(&model, &region)
        .await
        .unwrap_or_default();
    let xml_history = if smart_history.is_empty() {
        fus.fetch_version_xml_raw(&model, &region)
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let changelogs = fetch_changelogs(fus.http(), &model, &region, lang)
        .await
        .unwrap_or_default();
    let changelog_map: HashMap<String, Changelog> = changelogs
        .iter()
        .map(|c| (c.firmware.clone(), c.clone()))
        .collect();

    let (raw_items, source) = if !smart_history.is_empty() {
        (
            items_from_smart_history(smart_history, &changelog_map),
            "SmartHistory",
        )
    } else if let Some(xml) = xml_history {
        (items_from_version_xml(&xml, &changelog_map), "version.xml")
    } else {
        (Vec::new(), "none")
    };

    if raw_items.is_empty() && changelogs.is_empty() {
        return Err(AsgardError::VersionCheck(format!(
            "No firmware history or changelogs found for {model} ({region})"
        )));
    }

    let mut seen = HashSet::new();
    let mut items: Vec<HistoryItem> = raw_items
        .into_iter()
        .filter(|item| seen.insert(item.firmware.clone()))
        .collect();
    propagate_one_ui_versions(&mut items, &changelogs);

    Ok(HistoryResult {
        model,
        region,
        items,
        changelogs,
        source: source.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_item(build: &str, notes: Option<&str>) -> HistoryItem {
        HistoryItem {
            firmware: format!("{build}/{build}/{build}/{build}"),
            build: build.to_owned(),
            date: None,
            android_version: None,
            one_ui_version: None,
            changelog: notes.map(|n| Changelog {
                firmware: build.to_owned(),
                android_ver: None,
                rel_date: None,
                sec_patch: None,
                notes: Some(n.to_owned()),
            }),
        }
    }

    #[test]
    fn propagates_one_ui_and_detects_newer_build() {
        let mut items = vec![
            mk_item("S921BXXUIEZJD", Some("• Stability")),
            mk_item("S921BXXUHEZIF", Some("One UI 9\nFeatures")),
            mk_item("S921BXXUEDZDR", Some("One UI 8.5\nUpdates")),
            mk_item("S921BXXU1AXBA", Some("• Initial release")),
        ];
        propagate_one_ui_versions(&mut items, &[]);
        assert_eq!(items[0].one_ui_version.as_deref(), Some("One UI 9"));
        assert_eq!(items[2].one_ui_version.as_deref(), Some("One UI 8.5"));
        assert_eq!(items[3].one_ui_version, None);

        let hist = HistoryResult {
            model: "SM-S921B".into(),
            region: "XID".into(),
            items,
            changelogs: Vec::new(),
            source: "SmartHistory".into(),
        };
        assert!(has_newer_build_in_history(&hist, "S921BXXUHEZIF").is_some());
        assert!(has_newer_build_in_history(&hist, "S921BXXUIEZJD").is_none());
    }
}
