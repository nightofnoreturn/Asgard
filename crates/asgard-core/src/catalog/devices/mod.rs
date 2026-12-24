//! Pre-indexed in-memory Samsung Galaxy device catalog for search and grouping.

pub mod classify;
pub mod store;

use std::cmp::Ordering;
use std::collections::BTreeMap;

pub use classify::{
    GalaxyCategory, GalaxyTabSubCategory, classify_galaxy_category, classify_tab_subcategory,
    extract_lineup_key,
};
pub use store::{
    GalaxyDevice, GalaxyDeviceCache, default_device_cache_path, delete_galaxy_cache,
    fetch_and_cache_galaxy_devices, load_galaxy_cache,
};

/// Lineup bucket inside a Galaxy category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GalaxyLineupGroup {
    pub key: String,
    pub display_title: String,
    pub sort_num: Option<u32>,
    pub device_names: Vec<String>,
    pub total_variants: usize,
}

/// Hardware model variants sharing one marketing name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GalaxyModelGroup {
    pub marketing_name: String,
    pub variants: Vec<GalaxyDevice>,
}

/// Lowercased search record derived from a [`GalaxyDevice`].
#[derive(Debug, Clone, Default)]
pub struct IndexedGalaxyDevice {
    pub device: GalaxyDevice,
    pub display_label: String,
    name_lower: String,
    model_lower: String,
    codename_lower: String,
}

/// In-memory index supporting multi-token search and hierarchical browsing.
#[derive(Debug, Clone, Default)]
pub struct DeviceCatalog {
    pub synced_at_unix: u64,
    entries: Vec<IndexedGalaxyDevice>,
}

struct LineupAcc {
    key: String,
    sort_num: Option<u32>,
    names: BTreeMap<String, String>,
    total_variants: usize,
}

fn build_lineup_group(acc: LineupAcc) -> GalaxyLineupGroup {
    let mut device_names: Vec<String> = acc.names.into_values().collect();
    device_names.sort_by(|a, b| {
        a.len()
            .cmp(&b.len())
            .then_with(|| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()))
    });
    let display_title = if device_names.len() == 1 {
        device_names[0].clone()
    } else if acc.key.ends_with("Series") {
        acc.key.clone()
    } else {
        format!("{} Series", acc.key)
    };
    GalaxyLineupGroup {
        key: acc.key,
        display_title,
        sort_num: acc.sort_num,
        device_names,
        total_variants: acc.total_variants,
    }
}

fn compare_lineups(a: &GalaxyLineupGroup, b: &GalaxyLineupGroup, newest_first: bool) -> Ordering {
    if newest_first {
        let num_ord = match (a.sort_num, b.sort_num) {
            (Some(na), Some(nb)) => nb.cmp(&na),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        num_ord.then_with(|| a.key.to_ascii_lowercase().cmp(&b.key.to_ascii_lowercase()))
    } else {
        a.display_title
            .to_ascii_lowercase()
            .cmp(&b.display_title.to_ascii_lowercase())
    }
}

impl DeviceCatalog {
    pub fn from_cache(cache: &GalaxyDeviceCache) -> Self {
        let entries = cache
            .devices
            .iter()
            .cloned()
            .map(|device| IndexedGalaxyDevice {
                display_label: device.display_label(),
                name_lower: device.marketing_name.to_ascii_lowercase(),
                model_lower: device.model.to_ascii_lowercase(),
                codename_lower: device.device.to_ascii_lowercase(),
                device,
            })
            .collect();
        Self {
            synced_at_unix: cache.synced_at_unix,
            entries,
        }
    }

    pub fn entries(&self) -> &[IndexedGalaxyDevice] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn find_by_model(&self, model: &str) -> Option<&GalaxyDevice> {
        let needle = model.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return None;
        }
        self.entries
            .iter()
            .find(|e| e.model_lower == needle)
            .map(|e| &e.device)
    }

    /// Searches with prefix priority and multi-token matching; returns `(indices, total)`.
    pub fn search_indices(&self, query: &str, limit: usize) -> (Vec<usize>, usize) {
        let trimmed = query.trim().to_ascii_lowercase();
        if trimmed.is_empty() {
            return (
                (0..self.entries.len().min(limit)).collect(),
                self.entries.len(),
            );
        }

        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        let mut prefix_hits = Vec::new();
        let mut other_hits = Vec::new();

        for (idx, item) in self.entries.iter().enumerate() {
            let all_match = tokens.iter().all(|tok| {
                item.name_lower.contains(tok)
                    || item.model_lower.contains(tok)
                    || item.codename_lower.contains(tok)
            });
            if !all_match {
                continue;
            }
            if item.model_lower.starts_with(&trimmed) || item.name_lower.starts_with(&trimmed) {
                prefix_hits.push(idx);
            } else {
                other_hits.push(idx);
            }
        }

        let total = prefix_hits.len() + other_hits.len();
        prefix_hits.extend(other_hits);
        prefix_hits.truncate(limit);
        (prefix_hits, total)
    }

    pub fn category_counts(&self) -> Vec<(GalaxyCategory, usize)> {
        let mut counts = [0usize; 6];
        for item in &self.entries {
            let idx = match classify_galaxy_category(&item.device.marketing_name) {
                GalaxyCategory::A => 0,
                GalaxyCategory::M => 1,
                GalaxyCategory::S => 2,
                GalaxyCategory::Z => 3,
                GalaxyCategory::Tab => 4,
                GalaxyCategory::Other => 5,
            };
            counts[idx] += 1;
        }
        GalaxyCategory::ALL
            .iter()
            .copied()
            .enumerate()
            .map(|(i, cat)| (cat, counts[i]))
            .collect()
    }

    pub fn tab_subcategory_counts(&self) -> Vec<(GalaxyTabSubCategory, usize)> {
        let mut counts = [0usize; 4];
        for item in &self.entries {
            if classify_galaxy_category(&item.device.marketing_name) != GalaxyCategory::Tab {
                continue;
            }
            let idx = match classify_tab_subcategory(&item.device.marketing_name) {
                GalaxyTabSubCategory::TabS => 0,
                GalaxyTabSubCategory::TabA => 1,
                GalaxyTabSubCategory::TabM => 2,
                GalaxyTabSubCategory::OtherTab => 3,
            };
            counts[idx] += 1;
        }
        GalaxyTabSubCategory::ALL
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(i, sub)| (counts[i] > 0).then_some((sub, counts[i])))
            .collect()
    }

    pub fn lineups_for(
        &self,
        category: GalaxyCategory,
        tab_sub: Option<GalaxyTabSubCategory>,
    ) -> Vec<GalaxyLineupGroup> {
        let mut map: BTreeMap<String, LineupAcc> = BTreeMap::new();
        for item in &self.entries {
            let name = item.device.marketing_name.trim();
            if classify_galaxy_category(name) != category {
                continue;
            }
            let resolved_tab =
                (category == GalaxyCategory::Tab).then(|| classify_tab_subcategory(name));
            if let Some(wanted) = tab_sub
                && resolved_tab != Some(wanted)
            {
                continue;
            }
            let (lineup_key, sort_num) = extract_lineup_key(name, category, resolved_tab);
            let entry = map
                .entry(lineup_key.to_ascii_lowercase())
                .or_insert_with(|| LineupAcc {
                    key: lineup_key,
                    sort_num,
                    names: BTreeMap::new(),
                    total_variants: 0,
                });
            if entry.sort_num.is_none() {
                entry.sort_num = sort_num;
            }
            entry
                .names
                .entry(name.to_ascii_lowercase())
                .or_insert_with(|| name.to_owned());
            entry.total_variants += 1;
        }

        let mut out: Vec<GalaxyLineupGroup> = map.into_values().map(build_lineup_group).collect();
        let newest_first = !matches!(category, GalaxyCategory::Other)
            && !matches!(tab_sub, Some(GalaxyTabSubCategory::OtherTab));
        out.sort_by(|a, b| compare_lineups(a, b, newest_first));
        out
    }

    pub fn models_for_lineup(
        &self,
        category: GalaxyCategory,
        tab_sub: Option<GalaxyTabSubCategory>,
        lineup_key: &str,
    ) -> Vec<GalaxyModelGroup> {
        let target_key = lineup_key.to_ascii_lowercase();
        let mut grouped: BTreeMap<String, (String, Vec<GalaxyDevice>)> = BTreeMap::new();

        for item in &self.entries {
            let name = item.device.marketing_name.trim();
            if classify_galaxy_category(name) != category {
                continue;
            }
            let resolved_tab =
                (category == GalaxyCategory::Tab).then(|| classify_tab_subcategory(name));
            if let Some(wanted) = tab_sub
                && resolved_tab != Some(wanted)
            {
                continue;
            }
            let (item_key, _) = extract_lineup_key(name, category, resolved_tab);
            if item_key.to_ascii_lowercase() != target_key {
                continue;
            }
            let entry = grouped
                .entry(name.to_ascii_lowercase())
                .or_insert_with(|| (name.to_owned(), Vec::new()));
            entry.1.push(item.device.clone());
        }

        let mut out: Vec<GalaxyModelGroup> = grouped
            .into_values()
            .map(|(marketing_name, mut variants)| {
                variants.sort_by(|a, b| a.model.cmp(&b.model));
                GalaxyModelGroup {
                    marketing_name,
                    variants,
                }
            })
            .collect();
        out.sort_by(|a, b| {
            a.marketing_name
                .len()
                .cmp(&b.marketing_name.len())
                .then_with(|| {
                    a.marketing_name
                        .to_ascii_lowercase()
                        .cmp(&b.marketing_name.to_ascii_lowercase())
                })
        });
        out
    }

    pub fn variants_for_marketing_name(&self, marketing_name: &str) -> Vec<GalaxyDevice> {
        let needle = marketing_name.trim().to_ascii_lowercase();
        let mut variants: Vec<GalaxyDevice> = self
            .entries
            .iter()
            .filter(|e| e.device.marketing_name.trim().to_ascii_lowercase() == needle)
            .map(|e| e.device.clone())
            .collect();
        variants.sort_by(|a, b| a.model.cmp(&b.model));
        variants
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_catalog() -> DeviceCatalog {
        let devices = vec![
            GalaxyDevice {
                marketing_name: "Galaxy S24".to_owned(),
                device: "e1q".to_owned(),
                model: "SM-S921U".to_owned(),
            },
            GalaxyDevice {
                marketing_name: "Galaxy S24".to_owned(),
                device: "e1s".to_owned(),
                model: "SM-S921B".to_owned(),
            },
            GalaxyDevice {
                marketing_name: "Galaxy S24 Ultra".to_owned(),
                device: "e3q".to_owned(),
                model: "SM-S928B".to_owned(),
            },
            GalaxyDevice {
                marketing_name: "Galaxy Tab S9".to_owned(),
                device: "gts9".to_owned(),
                model: "SM-X710".to_owned(),
            },
        ];
        DeviceCatalog::from_cache(&GalaxyDeviceCache {
            synced_at_unix: 1,
            devices,
        })
    }

    #[test]
    fn searches_and_groups_lineups_and_variants() {
        let catalog = sample_catalog();
        let (hits, total) = catalog.search_indices("s24 ultra b", 20);
        assert_eq!(total, 1);
        assert_eq!(catalog.entries()[hits[0]].device.model, "SM-S928B");
        assert_eq!(
            catalog.tab_subcategory_counts(),
            vec![(GalaxyTabSubCategory::TabS, 1)]
        );

        let s_lineups = catalog.lineups_for(GalaxyCategory::S, None);
        assert_eq!(s_lineups.len(), 1);
        assert_eq!(s_lineups[0].display_title, "Galaxy S24 Series");
        assert_eq!(s_lineups[0].total_variants, 3);

        let models = catalog.models_for_lineup(GalaxyCategory::S, None, "Galaxy S24");
        assert_eq!(models[0].marketing_name, "Galaxy S24");
        let codes: Vec<&str> = models[0]
            .variants
            .iter()
            .map(|v| v.model.as_str())
            .collect();
        assert_eq!(codes, vec!["SM-S921B", "SM-S921U"]);
    }
}
