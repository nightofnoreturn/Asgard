//! Embedded TAC-to-IMEI generator with Luhn check-digit calculation.

use std::collections::{BTreeSet, HashMap};

const TACS_CSV: &str = include_str!("../../assets/tacs.csv");
const DUMMY_SERIALS: &[&str] = &["123456", "012345", "011111", "005555", "020202"];

/// Embedded database mapping model codes to valid Type Allocation Codes (TACs).
#[derive(Debug, Clone)]
pub struct ImeiDb {
    tacs_by_model: HashMap<String, BTreeSet<String>>,
}

impl Default for ImeiDb {
    fn default() -> Self {
        Self::load_embedded()
    }
}

impl ImeiDb {
    pub fn load_embedded() -> Self {
        Self::from_csv(TACS_CSV)
    }

    /// Parses TAC mappings from CSV rows formatted as `tac,model1,model2,...`.
    pub fn from_csv(csv_text: &str) -> Self {
        let mut tacs_by_model: HashMap<String, BTreeSet<String>> = HashMap::new();
        for (idx, line) in csv_text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || (idx == 0 && trimmed.starts_with("tac,")) {
                continue;
            }
            let mut cols = trimmed.split(',');
            let Some(tac) = cols.next().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            for raw_model in cols {
                let model = clean_up_model(raw_model);
                if !model.is_empty() {
                    tacs_by_model
                        .entry(model)
                        .or_default()
                        .insert(tac.to_owned());
                }
            }
        }
        Self { tacs_by_model }
    }

    /// Generates valid-Luhn candidate IMEIs for the given device model code.
    pub fn imeis_for_model(&self, model: &str) -> Vec<String> {
        let cleaned = clean_up_model(model);
        let Some(tacs) = self.tacs_by_model.get(&cleaned) else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(DUMMY_SERIALS.len() * tacs.len());
        for serial in DUMMY_SERIALS {
            for tac in tacs {
                out.push(append_luhn_check_digit(&format!("{tac}{serial}")));
            }
        }
        out
    }
}

fn clean_up_model(raw: &str) -> String {
    let trimmed = raw.trim();
    if !trimmed.contains('-') {
        return trimmed.to_owned();
    }
    let before_space = trimmed.split(' ').next().unwrap_or(trimmed);
    before_space
        .split('/')
        .next()
        .unwrap_or(before_space)
        .to_owned()
}

fn luhn_sum_mod10(full_imei: &str) -> u32 {
    let bytes = full_imei.as_bytes();
    let parity = bytes.len() % 2;
    let mut sum = 0u32;

    for (i, &b) in bytes.iter().enumerate().rev() {
        let mut d = (b as char).to_digit(10).unwrap_or(0);
        if i % 2 == parity {
            d *= 2;
        }
        if d > 9 {
            d -= 9;
        }
        sum += d;
    }

    sum % 10
}

/// Appends the 15th Luhn check digit to a 14-digit TAC + serial prefix.
pub fn append_luhn_check_digit(base_imei: &str) -> String {
    let padded = format!("{base_imei}0");
    let check = luhn_sum_mod10(&padded);
    let adjusted = if check == 0 { 0 } else { 10 - check };
    format!("{base_imei}{adjusted}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_luhn_imeis_for_known_model() {
        let db = ImeiDb::load_embedded();
        let imeis = db.imeis_for_model("SM-G998B");
        assert!(!imeis.is_empty());
        for imei in &imeis {
            assert_eq!(imei.len(), 15);
            assert_eq!(luhn_sum_mod10(imei), 0, "invalid Luhn IMEI {imei}");
        }
    }

    #[test]
    fn returns_empty_for_unknown_model() {
        let db = ImeiDb::load_embedded();
        assert!(db.imeis_for_model("SM-UNKNOWN999").is_empty());
    }
}
