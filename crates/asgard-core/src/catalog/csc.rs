//! Embedded CSC region database and ISO-3166 country name lookup.

const CSCS_CSV: &str = include_str!("../../assets/cscs.csv");

/// Sorted table mapping 2-letter ISO-3166 country codes to display names.
const ISO_COUNTRIES: &[(&str, &str)] = &[
    ("AE", "United Arab Emirates"),
    ("AF", "Afghanistan"),
    ("AL", "Albania"),
    ("AM", "Armenia"),
    ("AR", "Argentina"),
    ("AT", "Austria"),
    ("AU", "Australia"),
    ("AW", "Aruba"),
    ("AZ", "Azerbaijan"),
    ("BA", "Bosnia and Herzegovina"),
    ("BD", "Bangladesh"),
    ("BE", "Belgium"),
    ("BG", "Bulgaria"),
    ("BH", "Bahrain"),
    ("BO", "Bolivia"),
    ("BR", "Brazil"),
    ("BS", "Bahamas"),
    ("BY", "Belarus"),
    ("CA", "Canada"),
    ("CH", "Switzerland"),
    ("CI", "Ivory Coast"),
    ("CL", "Chile"),
    ("CN", "China"),
    ("CO", "Colombia"),
    ("CR", "Costa Rica"),
    ("CY", "Cyprus"),
    ("CZ", "Czechia"),
    ("DE", "Germany"),
    ("DK", "Denmark"),
    ("DM", "Dominica"),
    ("DO", "Dominican Republic"),
    ("DZ", "Algeria"),
    ("EC", "Ecuador"),
    ("EE", "Estonia"),
    ("EG", "Egypt"),
    ("ES", "Spain"),
    ("FI", "Finland"),
    ("FJ", "Fiji"),
    ("FK", "Falkland Islands"),
    ("FR", "France"),
    ("GB", "United Kingdom"),
    ("GE", "Georgia"),
    ("GF", "French Guiana"),
    ("GH", "Ghana"),
    ("GL", "Greenland"),
    ("GR", "Greece"),
    ("GT", "Guatemala"),
    ("GY", "Guyana"),
    ("HK", "Hong Kong"),
    ("HN", "Honduras"),
    ("HR", "Croatia"),
    ("HU", "Hungary"),
    ("ID", "Indonesia"),
    ("IE", "Ireland"),
    ("IL", "Israel"),
    ("IN", "India"),
    ("IQ", "Iraq"),
    ("IR", "Iran"),
    ("IS", "Iceland"),
    ("IT", "Italy"),
    ("JM", "Jamaica"),
    ("JO", "Jordan"),
    ("JP", "Japan"),
    ("KE", "Kenya"),
    ("KH", "Cambodia"),
    ("KR", "South Korea"),
    ("KW", "Kuwait"),
    ("KZ", "Kazakhstan"),
    ("LB", "Lebanon"),
    ("LI", "Liechtenstein"),
    ("LK", "Sri Lanka"),
    ("LT", "Lithuania"),
    ("LU", "Luxembourg"),
    ("LV", "Latvia"),
    ("LY", "Libya"),
    ("MA", "Morocco"),
    ("MD", "Moldova"),
    ("ME", "Montenegro"),
    ("MK", "North Macedonia"),
    ("MN", "Mongolia"),
    ("MO", "Macau"),
    ("MT", "Malta"),
    ("MU", "Mauritius"),
    ("MX", "Mexico"),
    ("MY", "Malaysia"),
    ("NG", "Nigeria"),
    ("NI", "Nicaragua"),
    ("NL", "Netherlands"),
    ("NO", "Norway"),
    ("NP", "Nepal"),
    ("NZ", "New Zealand"),
    ("OM", "Oman"),
    ("PA", "Panama"),
    ("PE", "Peru"),
    ("PG", "Papua New Guinea"),
    ("PH", "Philippines"),
    ("PK", "Pakistan"),
    ("PL", "Poland"),
    ("PR", "Puerto Rico"),
    ("PT", "Portugal"),
    ("PY", "Paraguay"),
    ("QA", "Qatar"),
    ("RO", "Romania"),
    ("RS", "Serbia"),
    ("RU", "Russia"),
    ("SA", "Saudi Arabia"),
    ("SE", "Sweden"),
    ("SG", "Singapore"),
    ("SI", "Slovenia"),
    ("SK", "Slovakia"),
    ("SN", "Senegal"),
    ("SR", "Suriname"),
    ("SV", "El Salvador"),
    ("SY", "Syria"),
    ("TH", "Thailand"),
    ("TN", "Tunisia"),
    ("TR", "Turkey"),
    ("TT", "Trinidad and Tobago"),
    ("TW", "Taiwan"),
    ("UA", "Ukraine"),
    ("US", "United States"),
    ("UY", "Uruguay"),
    ("UZ", "Uzbekistan"),
    ("VE", "Venezuela"),
    ("VN", "Vietnam"),
    ("XK", "Kosovo"),
    ("YE", "Yemen"),
    ("ZA", "South Africa"),
    ("ZM", "Zambia"),
];

/// Maps a 2-letter ISO-3166 region code used in `cscs.csv` to a display name.
pub fn country_name(code: &str) -> &str {
    let trimmed = code.trim();
    let upper = trimmed.to_ascii_uppercase();
    let key = if upper == "UK" { "GB" } else { upper.as_str() };
    ISO_COUNTRIES
        .binary_search_by_key(&key, |&(k, _)| k)
        .map(|idx| ISO_COUNTRIES[idx].1)
        .unwrap_or(trimmed)
}

/// A single CSC region entry parsed from `cscs.csv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CscItem {
    pub code: String,
    pub countries: Vec<String>,
    pub carriers: Vec<String>,
}

impl CscItem {
    /// Returns the human-readable region or country name for this CSC.
    pub fn region_name(&self) -> String {
        match self.code.as_str() {
            "CAU" => return "Caucasus".to_owned(),
            "CRM" => return "Latin America".to_owned(),
            "EUX" | "EUY" => return "Europe".to_owned(),
            "NEE" => return "Nordic Countries".to_owned(),
            "OLB" => return "Southeast Asia".to_owned(),
            "OXA" => return "Western Europe".to_owned(),
            "OXE" => return "CIS & UAE".to_owned(),
            "OXX" => return "Multi-Europe".to_owned(),
            "SEB" => return "Baltic States".to_owned(),
            "SEE" => return "South East Europe".to_owned(),
            "SWA" => return "Middle East & West Asia".to_owned(),
            _ => {}
        }

        match self.countries.len() {
            0 => "Global".to_owned(),
            1 => country_name(&self.countries[0]).to_owned(),
            2 => format!(
                "{} & {}",
                country_name(&self.countries[0]),
                country_name(&self.countries[1])
            ),
            n => format!("{} (+{})", country_name(&self.countries[0]), n - 1),
        }
    }

    /// Formats the region label as `Country/Region (CSC)`.
    pub fn region_label(&self) -> String {
        format!("{} ({})", self.region_name(), self.code)
    }

    /// Returns a comma-separated carrier list when carrier-specific entries exist.
    pub fn carrier_summary(&self) -> Option<String> {
        (!self.carriers.is_empty()).then(|| self.carriers.join(", "))
    }
}

/// Embedded database of CSC region codes bundled into `asgard-core`.
#[derive(Debug, Clone)]
pub struct CscDb {
    items: Vec<CscItem>,
}

impl Default for CscDb {
    fn default() -> Self {
        Self::load_embedded()
    }
}

fn split_semicolon_list(raw: Option<&str>) -> Vec<String> {
    raw.map(|s| {
        s.split(';')
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(ToOwned::to_owned)
            .collect()
    })
    .unwrap_or_default()
}

impl CscDb {
    pub fn load_embedded() -> Self {
        Self::from_csv(CSCS_CSV)
    }

    /// Parses CSC entries from CSV text formatted as `csc,countries,carriers`.
    pub fn from_csv(csv_text: &str) -> Self {
        let mut items = Vec::new();
        for (idx, line) in csv_text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || (idx == 0 && trimmed.starts_with("csc,")) {
                continue;
            }
            let mut parts = trimmed.splitn(3, ',');
            let Some(code) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            items.push(CscItem {
                code: code.to_owned(),
                countries: split_semicolon_list(parts.next()),
                carriers: split_semicolon_list(parts.next()),
            });
        }
        items.sort_by(|a, b| {
            a.region_name()
                .to_ascii_lowercase()
                .cmp(&b.region_name().to_ascii_lowercase())
                .then_with(|| a.code.cmp(&b.code))
        });
        Self { items }
    }

    pub fn all(&self) -> &[CscItem] {
        &self.items
    }

    pub fn find_exact(&self, code: &str) -> Option<&CscItem> {
        let upper = code.trim().to_ascii_uppercase();
        self.items.iter().find(|item| item.code == upper)
    }

    /// Case-insensitive search across CSC code, region label, country, and carrier names.
    pub fn search(&self, query: &str) -> Vec<&CscItem> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.items.iter().collect();
        }
        self.items
            .iter()
            .filter(|item| {
                item.code.to_ascii_lowercase().contains(&q)
                    || item.region_label().to_ascii_lowercase().contains(&q)
                    || item.countries.iter().any(|c| {
                        c.to_ascii_lowercase().contains(&q)
                            || country_name(c).to_ascii_lowercase().contains(&q)
                    })
                    || item
                        .carriers
                        .iter()
                        .any(|c| c.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_country_table_is_strictly_sorted() {
        for pair in ISO_COUNTRIES.windows(2) {
            assert!(
                pair[0].0 < pair[1].0,
                "ISO_COUNTRIES out of order: {} >= {}",
                pair[0].0,
                pair[1].0
            );
        }
        assert_eq!(country_name("UK"), "United Kingdom");
        assert_eq!(country_name("gb"), "United Kingdom");
        assert_eq!(country_name("ZZ"), "ZZ");
    }

    #[test]
    fn csc_db_loads_and_searches_embedded_entries() {
        let db = CscDb::load_embedded();
        assert!(db.all().len() > 400);

        let xid = db.find_exact("XID").expect("XID must exist in cscs.csv");
        assert!(xid.countries.iter().any(|c| c == "ID"));
        assert_eq!(xid.region_label(), "Indonesia (XID)");

        let eux = db.find_exact("EUX").expect("EUX must exist in cscs.csv");
        assert_eq!(eux.region_label(), "Europe (EUX)");

        let matches = db.search("indonesia");
        assert!(matches.iter().any(|item| item.code == "XID"));
        assert_eq!(db.all()[0].region_name(), "Afghanistan");
    }
}
