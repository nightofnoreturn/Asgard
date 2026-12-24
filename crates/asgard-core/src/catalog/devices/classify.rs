//! Classification and lineup grouping rules for Samsung Galaxy marketing names.

/// Top-level Samsung Galaxy product categories displayed in the catalog browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GalaxyCategory {
    A,
    M,
    S,
    Z,
    Tab,
    Other,
}

impl GalaxyCategory {
    pub const ALL: [Self; 6] = [Self::A, Self::M, Self::S, Self::Z, Self::Tab, Self::Other];

    pub fn title(self) -> &'static str {
        match self {
            Self::A => "Galaxy A Series",
            Self::M => "Galaxy M Series",
            Self::S => "Galaxy S Series",
            Self::Z => "Galaxy Z Series",
            Self::Tab => "Galaxy Tab Series",
            Self::Other => "Other Galaxy Series",
        }
    }
}

/// Sub-categories inside `Galaxy Tab Series`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GalaxyTabSubCategory {
    TabS,
    TabA,
    TabM,
    OtherTab,
}

impl GalaxyTabSubCategory {
    pub const ALL: [Self; 4] = [Self::TabS, Self::TabA, Self::TabM, Self::OtherTab];

    pub fn title(self) -> &'static str {
        match self {
            Self::TabS => "Galaxy Tab S",
            Self::TabA => "Galaxy Tab A",
            Self::TabM => "Galaxy Tab M",
            Self::OtherTab => "Other Galaxy Tab",
        }
    }
}

/// Classifies a Galaxy marketing name into its top-level browse category.
pub fn classify_galaxy_category(marketing_name: &str) -> GalaxyCategory {
    let lower = marketing_name.trim().to_ascii_lowercase();
    if lower.contains("tab") {
        return GalaxyCategory::Tab;
    }

    if let Some(after_z) = lower.strip_prefix("galaxy z") {
        let trimmed = after_z.trim_start();
        if after_z.starts_with(' ')
            || trimmed.starts_with("fold")
            || trimmed.starts_with("flip")
            || trimmed.starts_with("tri")
        {
            return GalaxyCategory::Z;
        }
    }
    if let Some(after_fold) = lower.strip_prefix("galaxy fold")
        && after_fold
            .chars()
            .next()
            .is_none_or(|c| c == ' ' || c.is_ascii_digit())
    {
        return GalaxyCategory::Z;
    }
    if starts_with_digit_after(&lower, "galaxy s") {
        return GalaxyCategory::S;
    }
    if starts_with_digit_after(&lower, "galaxy a") {
        return GalaxyCategory::A;
    }
    if starts_with_digit_after(&lower, "galaxy m") {
        return GalaxyCategory::M;
    }

    GalaxyCategory::Other
}

fn starts_with_digit_after(lower: &str, prefix: &str) -> bool {
    lower
        .strip_prefix(prefix)
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_digit())
}

/// Classifies a `Galaxy Tab` marketing name into `Tab S`, `Tab A`, `Tab M`, or `Other Galaxy Tab`.
pub fn classify_tab_subcategory(marketing_name: &str) -> GalaxyTabSubCategory {
    let lower = marketing_name.trim().to_ascii_lowercase();
    let Some(idx) = lower.find("tab") else {
        return GalaxyTabSubCategory::OtherTab;
    };
    let rest = lower[idx + 3..].trim_start();
    let mut chars = rest.chars();
    let Some(first) = chars.next() else {
        return GalaxyTabSubCategory::OtherTab;
    };
    let boundary_ok = chars
        .next()
        .is_none_or(|c| c.is_ascii_digit() || !c.is_ascii_alphabetic());

    if !boundary_ok {
        return GalaxyTabSubCategory::OtherTab;
    }

    match first {
        's' => GalaxyTabSubCategory::TabS,
        'a' => GalaxyTabSubCategory::TabA,
        'm' => GalaxyTabSubCategory::TabM,
        _ => GalaxyTabSubCategory::OtherTab,
    }
}

fn leading_digits(s: &str) -> Option<(u32, &str)> {
    let end = s
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map_or(s.len(), |(i, _)| i);
    if end == 0 {
        return None;
    }
    let num = s[..end].parse::<u32>().ok()?;
    Some((num, &s[end..]))
}

fn extract_numeric_series(lower: &str, prefix: &str, title: &str) -> Option<(String, Option<u32>)> {
    let rest = lower.strip_prefix(prefix)?;
    let (num, _) = leading_digits(rest)?;
    Some((format!("{title}{num}"), Some(num)))
}

fn extract_z_lineup(lower: &str) -> Option<(String, Option<u32>)> {
    if lower.contains("trifold") {
        return Some(("Galaxy Z TriFold".to_owned(), Some(100)));
    }
    if let Some(pos) = lower.find("fold") {
        let after = lower[pos + 4..].trim_start();
        if let Some((num, _)) = leading_digits(after) {
            return Some((format!("Galaxy Z Fold{num}"), Some(num)));
        }
        if lower.starts_with("galaxy z") {
            return Some(("Galaxy Z Fold".to_owned(), Some(1)));
        }
        return Some(("Galaxy Fold".to_owned(), Some(1)));
    }
    if let Some(pos) = lower.find("flip") {
        let after = lower[pos + 4..].trim_start();
        if let Some((num, _)) = leading_digits(after) {
            return Some((format!("Galaxy Z Flip{num}"), Some(num)));
        }
        return Some(("Galaxy Z Flip".to_owned(), Some(1)));
    }
    None
}

fn extract_tab_lineup(lower: &str, sub: GalaxyTabSubCategory) -> Option<(String, Option<u32>)> {
    let tab_pos = lower.find("tab")?;
    let after_tab = lower[tab_pos + 3..].trim_start();
    let (prefix_ch, base_title) = match sub {
        GalaxyTabSubCategory::TabS => ('s', "Galaxy Tab S"),
        GalaxyTabSubCategory::TabA => ('a', "Galaxy Tab A"),
        GalaxyTabSubCategory::TabM => ('m', "Galaxy Tab M"),
        GalaxyTabSubCategory::OtherTab => {
            if let Some(after_active) = after_tab.strip_prefix("active") {
                let rest = after_active.trim_start();
                if let Some((num, _)) = leading_digits(rest) {
                    return Some((format!("Galaxy Tab Active{num}"), Some(num)));
                }
                return Some(("Galaxy Tab Active".to_owned(), Some(1)));
            }
            if after_tab.starts_with("e ") || after_tab == "e" || after_tab.starts_with("e8") {
                return Some(("Galaxy Tab E".to_owned(), None));
            }
            if after_tab.starts_with("pro") {
                return Some(("Galaxy Tab Pro".to_owned(), None));
            }
            let (num, _) = leading_digits(after_tab)?;
            return Some((format!("Galaxy Tab {num}"), Some(num)));
        }
    };

    let rest = after_tab.strip_prefix(prefix_ch)?;
    if let Some((num, _)) = leading_digits(rest) {
        Some((format!("{base_title}{num}"), Some(num)))
    } else {
        Some((base_title.to_owned(), Some(1)))
    }
}

fn extract_other_lineup(lower: &str) -> Option<(String, Option<u32>)> {
    const NUMERIC_PREFIXES: [(&str, &str); 11] = [
        ("galaxy note", "Galaxy Note"),
        ("galaxy f", "Galaxy F"),
        ("galaxy j", "Galaxy J"),
        ("galaxy c", "Galaxy C"),
        ("galaxy e", "Galaxy E"),
        ("galaxy xcover", "Galaxy XCover"),
        ("galaxy watch", "Galaxy Watch"),
        ("galaxy buddy", "Galaxy Buddy"),
        ("galaxy quantum", "Galaxy Quantum"),
        ("galaxy wide", "Galaxy Wide"),
        ("galaxy jump", "Galaxy Jump"),
    ];
    for (prefix_lower, prefix_title) in NUMERIC_PREFIXES {
        if let Some(after) = lower.strip_prefix(prefix_lower) {
            let rest = after.trim_start();
            if let Some((num, _)) = leading_digits(rest) {
                return Some((format!("{prefix_title}{num}"), Some(num)));
            }
            if after.is_empty() || after.starts_with(' ') || prefix_lower == "galaxy note" {
                return Some((prefix_title.to_owned(), None));
            }
        }
    }
    for (prefix_lower, prefix_title) in [
        ("galaxy ace", "Galaxy Ace"),
        ("galaxy core", "Galaxy Core"),
        ("galaxy grand", "Galaxy Grand"),
    ] {
        if lower.starts_with(prefix_lower) {
            return Some((prefix_title.to_owned(), None));
        }
    }
    None
}

/// Extracts `(canonical_lineup_key, optional_generation_number)` for grouping related models.
pub fn extract_lineup_key(
    marketing_name: &str,
    category: GalaxyCategory,
    tab_sub: Option<GalaxyTabSubCategory>,
) -> (String, Option<u32>) {
    let trimmed = marketing_name.trim();
    let lower = trimmed.to_ascii_lowercase();

    let extracted = match category {
        GalaxyCategory::S => extract_numeric_series(&lower, "galaxy s", "Galaxy S"),
        GalaxyCategory::A => extract_numeric_series(&lower, "galaxy a", "Galaxy A"),
        GalaxyCategory::M => extract_numeric_series(&lower, "galaxy m", "Galaxy M"),
        GalaxyCategory::Z => extract_z_lineup(&lower),
        GalaxyCategory::Tab => {
            let sub = tab_sub.unwrap_or_else(|| classify_tab_subcategory(trimmed));
            extract_tab_lineup(&lower, sub)
        }
        GalaxyCategory::Other => extract_other_lineup(&lower),
    };

    extracted.unwrap_or_else(|| (trimmed.to_owned(), None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_categories_and_tab_subcategories() {
        assert_eq!(
            classify_galaxy_category("Galaxy S24 Ultra"),
            GalaxyCategory::S
        );
        assert_eq!(classify_galaxy_category("Galaxy A55 5G"), GalaxyCategory::A);
        assert_eq!(classify_galaxy_category("Galaxy M34 5G"), GalaxyCategory::M);
        assert_eq!(
            classify_galaxy_category("Galaxy Z Fold6"),
            GalaxyCategory::Z
        );
        assert_eq!(
            classify_galaxy_category("Galaxy Z Flip7 FE"),
            GalaxyCategory::Z
        );
        assert_eq!(
            classify_galaxy_category("Galaxy Fold 5G"),
            GalaxyCategory::Z
        );
        assert_eq!(
            classify_galaxy_category("Galaxy Folder2"),
            GalaxyCategory::Other
        );
        assert_eq!(
            classify_galaxy_category("Galaxy Note20 Ultra"),
            GalaxyCategory::Other
        );
        assert_eq!(
            classify_galaxy_category("Galaxy Tab S9 Ultra"),
            GalaxyCategory::Tab
        );
        assert_eq!(
            classify_tab_subcategory("Galaxy Tab S10+"),
            GalaxyTabSubCategory::TabS
        );
        assert_eq!(
            classify_tab_subcategory("Galaxy TabS2 9.7"),
            GalaxyTabSubCategory::TabS
        );
        assert_eq!(
            classify_tab_subcategory("Galaxy Tab A9+"),
            GalaxyTabSubCategory::TabA
        );
        assert_eq!(
            classify_tab_subcategory("Galaxy Tab Active5 5G"),
            GalaxyTabSubCategory::OtherTab
        );
        assert_eq!(
            classify_tab_subcategory("Galaxy Tab Advanced2"),
            GalaxyTabSubCategory::OtherTab
        );
    }
}
