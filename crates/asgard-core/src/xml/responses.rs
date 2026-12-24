//! XML response parsers for FUS history and binary metadata endpoints.

use roxmltree::{Document, Node};

use crate::catalog::BinaryFileInfo;
use crate::crypto::md5_bytes;
use crate::error::{AsgardError, Result};
use crate::xml::requests::get_logic_check;

/// Entry returned by the `SmartHistory.do` XML response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartBinaryInfo {
    pub sequence: i32,
    pub model_name: String,
    pub sw_version: String,
    pub local_code: String,
    pub os_name: Option<String>,
    pub open_date: Option<String>,
}

fn first_descendant<'a, 'input>(node: Node<'a, 'input>, tag: &str) -> Option<Node<'a, 'input>> {
    node.descendants()
        .find(|n| n.is_element() && n.tag_name().name() == tag)
}

fn first_data_by_tag(node: Node<'_, '_>, tag: &str) -> Option<String> {
    let el = first_descendant(node, tag)?;
    let data = first_descendant(el, "Data")?;
    Some(data.text().unwrap_or_default().to_owned())
}

fn first_text_by_tag(node: Node<'_, '_>, tag: &str) -> Option<String> {
    let el = first_descendant(node, tag)?;
    Some(el.text().unwrap_or_default().to_owned())
}

fn first_value_by_tag(node: Node<'_, '_>, tag: &str) -> Option<String> {
    first_data_by_tag(node, tag)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| first_text_by_tag(node, tag).filter(|s| !s.trim().is_empty()))
}

/// Extracts `<FUSBody><Results><Status>` if present.
pub fn extract_fus_status(xml_str: &str) -> Option<String> {
    let doc = Document::parse(xml_str).ok()?;
    let body = first_descendant(doc.root(), "FUSBody")?;
    let results = first_descendant(body, "Results")?;
    first_text_by_tag(results, "Status").map(|s| s.trim().to_owned())
}

/// Parses `SmartHistory.do` XML into sequence-sorted non-placeholder firmware entries.
pub fn parse_history_infos(xml_str: &str) -> Vec<SmartBinaryInfo> {
    let Ok(doc) = Document::parse(xml_str) else {
        return Vec::new();
    };
    let mut items: Vec<SmartBinaryInfo> = doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "BINARY_INFO")
        .filter_map(|info| {
            let sequence = first_data_by_tag(info, "BINARY_SEQUENCE")?
                .trim()
                .parse::<i32>()
                .ok()?;
            let os_name = first_data_by_tag(info, "BINARY_OS_NAME");
            if os_name.as_deref() == Some("Z(Android 99)") {
                return None;
            }
            Some(SmartBinaryInfo {
                sequence,
                model_name: first_data_by_tag(info, "BINARY_MODEL_NAME").unwrap_or_default(),
                sw_version: first_data_by_tag(info, "BINARY_SW_VERSION").unwrap_or_default(),
                local_code: first_data_by_tag(info, "BINARY_LOCAL_CODE").unwrap_or_default(),
                os_name,
                open_date: first_data_by_tag(info, "BINARY_OPEN_DATE"),
            })
        })
        .collect();
    items.sort_by_key(|item| item.sequence);
    items
}

fn extract_v4_key(doc: &Document<'_>) -> Option<([u8; 16], String)> {
    let body = first_descendant(doc.root(), "FUSBody")?;
    let results = first_descendant(body, "Results")?;
    let fw_ver = first_data_by_tag(results, "LATEST_FW_VERSION")
        .or_else(|| first_data_by_tag(results, "BINARY_SW_VERSION"))?;
    let put = first_descendant(body, "Put")?;
    let logic_val = first_data_by_tag(put, "LOGIC_VALUE_FACTORY")
        .or_else(|| first_data_by_tag(put, "LOGIC_VALUE_HOME"))?;
    let dec_key = get_logic_check(&fw_ver, &logic_val);
    (!dec_key.is_empty()).then(|| (md5_bytes(dec_key.as_bytes()), dec_key))
}

fn model_match_score(file_segment: &str, model: &str) -> usize {
    // Version tokens always contain digits and are >= 6 chars, avoiding short prefixes like "AP".
    if file_segment.len() < 6 || !file_segment.bytes().any(|b| b.is_ascii_digit()) {
        return 0;
    }
    let mut best = 0usize;
    let mut current = model;
    while !current.is_empty() && !current.ends_with('-') {
        let model_suffix = current.split('-').nth(1).unwrap_or(current);
        let joined_model = current.replace('-', "");
        if model_suffix.len() >= 2 && file_segment.starts_with(model_suffix) {
            best = best.max(model_suffix.len());
        }
        if joined_model.len() >= 3 && file_segment.starts_with(&joined_model) {
            best = best.max(joined_model.len());
        }
        let Some(last_idx) = current.char_indices().last().map(|(i, _)| i) else {
            break;
        };
        current = &current[..last_idx];
    }
    best
}

fn segment_index(file: Option<&str>, model: &str) -> Option<usize> {
    file.filter(|s| !s.trim().is_empty())?
        .split('_')
        .enumerate()
        .filter_map(|(idx, seg)| {
            let score = model_match_score(seg, model);
            (score > 0).then_some((idx, score))
        })
        .max_by(|(idx_a, score_a), (idx_b, score_b)| {
            score_a.cmp(score_b).then_with(|| idx_b.cmp(idx_a))
        })
        .map(|(idx, _)| idx)
}

fn segment_pair<'a>(file: &'a Option<String>, model: &str) -> (Option<&'a str>, Option<&'a str>) {
    match (file.as_deref(), segment_index(file.as_deref(), model)) {
        (Some(cf), Some(ci)) => {
            let parts: Vec<&str> = cf.split('_').collect();
            (parts.get(ci).copied(), parts.get(ci + 1).copied())
        }
        _ => (None, None),
    }
}

fn verify_served_version(
    put: Node<'_, '_>,
    fw: &str,
    model: &str,
    info: BinaryFileInfo,
) -> Result<BinaryFileInfo> {
    let data_file = [
        "DEVICE_USER_DATA_FILE",
        "DEVICE_BOOT_FILE",
        "DEVICE_PDA_CODE1_FILE",
    ]
    .iter()
    .find_map(|tag| first_data_by_tag(put, tag).filter(|s| !s.trim().is_empty()));
    let Some(file) = data_file else {
        return Ok(info);
    };
    let Some(data_idx) = segment_index(Some(&file), model) else {
        return Ok(info);
    };
    let fw_parts: Vec<&str> = fw.split('/').collect();
    if fw_parts.len() != 4 {
        return Ok(info);
    }
    let split: Vec<&str> = file.split('_').collect();
    let Some(&version) = split.get(data_idx) else {
        return Ok(info);
    };
    let version_suffix = split.get(data_idx + 1).copied();
    let csc_file = first_value_by_tag(put, "DEVICE_CSC_HOME_FILE")
        .or_else(|| first_value_by_tag(put, "DEVICE_CSC_FILE"));
    let cp_file = first_value_by_tag(put, "DEVICE_PHONE_FONT_FILE");
    let pda_file = first_value_by_tag(put, "DEVICE_PDA_CODE1_FILE");

    let (served_csc, csc_suffix) = segment_pair(&csc_file, model);
    let (served_cp, cp_suffix) = segment_pair(&cp_file, model);
    let (served_pda, _) = segment_pair(&pda_file, model);

    let eff_csc = served_csc.or(version_suffix).unwrap_or("");
    let eff_cp = served_cp.unwrap_or(version);
    let eff_pda = served_pda.unwrap_or(version);
    let served = format!("{version}/{eff_csc}/{eff_cp}/{eff_pda}");

    let csc_ok = fw_parts[1]
        .split('_')
        .nth(1)
        .is_none_or(|s| Some(s) == csc_suffix);
    let cp_ok = fw_parts[2]
        .split('_')
        .nth(1)
        .is_none_or(|s| Some(s) == cp_suffix);
    if served != fw || Some(fw_parts[3]) != served_pda || !csc_ok || !cp_ok {
        return Err(AsgardError::VersionMismatch {
            requested: fw.to_owned(),
            served,
            info: Box::new(info),
        });
    }
    Ok(info)
}

/// Parses a `BINARY_INFORM` XML response into [`BinaryFileInfo`].
pub fn parse_binary_inform(
    xml_str: &str,
    fw: &str,
    model: &str,
    region: &str,
    allow_mismatch: bool,
) -> Result<BinaryFileInfo> {
    let doc = Document::parse(xml_str)?;
    let body = first_descendant(doc.root(), "FUSBody").ok_or_else(|| AsgardError::FusStatus {
        status: "MISSING_BODY".into(),
        raw: xml_str.to_owned(),
    })?;
    let status = first_descendant(body, "Results")
        .and_then(|r| first_text_by_tag(r, "Status"))
        .unwrap_or_default()
        .trim()
        .to_owned();

    match status.as_str() {
        "F01" => return Err(AsgardError::InvalidFirmware),
        "408" => return Err(AsgardError::InvalidImeiOrSerial),
        "401" => return Err(AsgardError::Unauthorized),
        "200" | "S00" => {}
        _ => {
            return Err(AsgardError::FusStatus {
                status,
                raw: xml_str.to_owned(),
            });
        }
    }

    let no_bin = || AsgardError::NoBinaryFile {
        model: model.to_owned(),
        region: region.to_owned(),
    };
    let put = first_descendant(body, "Put").ok_or_else(no_bin)?;
    let size = first_data_by_tag(put, "BINARY_BYTE_SIZE")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .ok_or_else(no_bin)?;
    let file_name = first_data_by_tag(put, "BINARY_NAME")
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(no_bin)?;
    let path = first_data_by_tag(put, "MODEL_PATH").ok_or_else(no_bin)?;
    let crc32 = first_data_by_tag(put, "BINARY_CRC")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|v| v as u32);
    let logic_val = first_data_by_tag(put, "LOGIC_VALUE_FACTORY")
        .or_else(|| first_data_by_tag(put, "LOGIC_VALUE_HOME"))
        .unwrap_or_default();

    let info = BinaryFileInfo {
        path,
        file_name,
        size,
        crc32,
        v4_key: extract_v4_key(&doc),
        fw_ver: first_data_by_tag(put, "BINARY_SW_VERSION"),
        model_type: first_data_by_tag(put, "DEVICE_MODEL_TYPE"),
        logic_val,
    };
    if allow_mismatch {
        Ok(info)
    } else {
        verify_served_version(put, fw, model, info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_binary_inform_with_v4_key_and_crc() {
        let xml = r#"<FUSMsg><FUSBody><Results><Status>200</Status>
          <LATEST_FW_VERSION><Data>S928BXXU1AXB5/S928BOXM1AXB5/S928BXXU1AXB5/S928BXXU1AXB5</Data></LATEST_FW_VERSION>
        </Results><Put>
          <BINARY_BYTE_SIZE><Data>17179869184</Data></BINARY_BYTE_SIZE>
          <BINARY_NAME><Data>SM-S928B_1_20240220120000_abcd1234_fac.zip.enc4</Data></BINARY_NAME>
          <MODEL_PATH><Data>SM-S928B/XID/</Data></MODEL_PATH>
          <BINARY_CRC><Data>3735928559</Data></BINARY_CRC>
          <LOGIC_VALUE_FACTORY><Data>0123456789ABCDEF</Data></LOGIC_VALUE_FACTORY>
        </Put></FUSBody></FUSMsg>"#;
        let info = parse_binary_inform(
            xml,
            "S928BXXU1AXB5/S928BOXM1AXB5/S928BXXU1AXB5/S928BXXU1AXB5",
            "SM-S928B",
            "XID",
            false,
        )
        .expect("inform parses");
        assert_eq!(info.size, 17_179_869_184);
        assert_eq!(info.crc32, Some(0xDEAD_BEEF));
        assert!(info.v4_key.is_some());
    }

    #[test]
    fn avoids_false_prefix_match_on_a_series_ap_package() {
        let xml = r#"<FUSMsg><FUSBody><Results><Status>200</Status>
          <LATEST_FW_VERSION><Data>A075FXXU7DZJ5/A075FOLM7DZJ5/A075FXXU7DZJ5/A075FXXU7DZJ5</Data></LATEST_FW_VERSION>
        </Results><Put>
          <BINARY_BYTE_SIZE><Data>9000000000</Data></BINARY_BYTE_SIZE>
          <BINARY_NAME><Data>SM-A075F_1_20261101120000_abcd1234_fac.zip.enc4</Data></BINARY_NAME>
          <MODEL_PATH><Data>SM-A075F/XID/</Data></MODEL_PATH>
          <DEVICE_PDA_CODE1_FILE><Data>AP_A075FXXU7DZJ5_QB12345_REV00.tar.md5</Data></DEVICE_PDA_CODE1_FILE>
          <DEVICE_CSC_FILE><Data>CSC_OLM_A075FOLM7DZJ5_QB12345_REV00.tar.md5</Data></DEVICE_CSC_FILE>
          <DEVICE_PHONE_FONT_FILE><Data>CP_A075FXXU7DZJ5_CP12345_REV00.tar.md5</Data></DEVICE_PHONE_FONT_FILE>
          <LOGIC_VALUE_FACTORY><Data>0123456789ABCDEF</Data></LOGIC_VALUE_FACTORY>
        </Put></FUSBody></FUSMsg>"#;
        let info = parse_binary_inform(
            xml,
            "A075FXXU7DZJ5/A075FOLM7DZJ5/A075FXXU7DZJ5/A075FXXU7DZJ5",
            "SM-A075F",
            "XID",
            false,
        )
        .expect("AP segment must not match SM-A075F");
        assert_eq!(info.size, 9_000_000_000);
    }
}
