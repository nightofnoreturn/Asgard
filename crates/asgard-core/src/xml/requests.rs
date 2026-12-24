//! XML request builders and `LOGIC_CHECK` token derivation for FUS endpoints.

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn data_node(tag: &str, value: &str) -> String {
    format!("<{tag}><Data>{}</Data></{tag}>", escape_xml(value))
}

fn text_node(tag: &str, value: &str) -> String {
    format!("<{tag}>{}</{tag}>", escape_xml(value))
}

/// Computes the `LOGIC_CHECK` token by indexing `input` with the low nibble of `nonce` bytes.
pub fn get_logic_check(input: &str, nonce: &str) -> String {
    let bytes = input.as_bytes();
    if bytes.len() < 16 {
        return String::new();
    }
    nonce
        .bytes()
        .map(|b| bytes[(b as usize) & 0x0F] as char)
        .collect()
}

/// Builds the XML request payload for `SmartHistory.do`.
pub fn create_history_request(model: &str, region: &str) -> String {
    format!(
        "<FUSMsg><FUSHdr>{}{}{}</FUSHdr><FUSBody><Put>{}{}{}</Put></FUSBody></FUSMsg>",
        text_node("ProtoVer", "1"),
        text_node("SessionID", "0"),
        text_node("MsgID", "1"),
        data_node("ACCESS_MODE", "1"),
        data_node("BINARY_MODEL_NAME", model.trim()),
        data_node("BINARY_LOCAL_CODE", region.trim()),
    )
}

/// Builds the XML request payload for binary metadata lookup endpoints.
pub fn create_binary_inform(
    fw: &str,
    model: &str,
    region: &str,
    nonce: &str,
    imei_serial: &str,
    legacy: bool,
) -> String {
    let logic_check = get_logic_check(fw, nonce);
    let mut parts = fw.split('/');
    let (pda, csc, phone, data) = (
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
    );

    let mut put = String::new();
    if !legacy {
        put.push_str(&text_node("CmdID", "1"));
        put.push_str(&data_node("REQUEST_TYPE", "2"));
        put.push_str(&data_node("BINARY_SW_VERSION", fw));
        put.push_str(&data_node("DEVICE_SN_NUMBER", ""));
        put.push_str(&data_node("BINARY_LOCAL_CODE", region));
        put.push_str(&data_node("BINARY_MODEL_NAME", model));
    } else {
        put.push_str(&data_node("CLIENT_PRODUCT", "Smart Switch"));
        put.push_str(&data_node("CLIENT_VERSION", "4.3.23123_1"));
        put.push_str(&data_node("DEVICE_IMEI_PUSH", imei_serial.trim()));
        put.push_str(&data_node("DEVICE_FW_VERSION", fw.trim()));
        put.push_str(&data_node("DEVICE_LOCAL_CODE", region.trim()));
        put.push_str(&data_node("DEVICE_AID_CODE", region.trim()));
        put.push_str(&data_node("DEVICE_MODEL_NAME", model.trim()));
        put.push_str(&data_node("DEVICE_CONTENTS_DATA_VERSION", data.trim()));
        put.push_str(&data_node("DEVICE_CSC_CODE2_VERSION", csc.trim()));
        put.push_str(&data_node("DEVICE_PDA_CODE1_VERSION", pda.trim()));
        put.push_str(&data_node("DEVICE_PHONE_FONT_VERSION", phone.trim()));
    }

    put.push_str(&data_node("ACCESS_MODE", if legacy { "2" } else { "1" }));
    put.push_str(&data_node("BINARY_NATURE", "1"));
    put.push_str(&data_node("LOGIC_CHECK", logic_check.trim()));
    put.push_str(
        "<CLIENT_LANGUAGE><Type>String</Type><Type>ISO 3166-1-alpha-3</Type>\
         <Data>1033</Data></CLIENT_LANGUAGE>",
    );

    match region {
        "EUX" => {
            put.push_str(&data_node("DEVICE_CC_CODE", "DE"));
            put.push_str(&data_node("MCC_NUM", "262"));
            put.push_str(&data_node("MNC_NUM", "01"));
        }
        "EUY" => {
            put.push_str(&data_node("DEVICE_CC_CODE", "RS"));
            put.push_str(&data_node("MCC_NUM", "220"));
            put.push_str(&data_node("MNC_NUM", "01"));
        }
        _ => {}
    }

    let get_tag = if legacy {
        "<LATEST_FW_VERSION/>"
    } else {
        "<BINARY_SW_VERSION/>"
    };
    format!(
        "<FUSMsg><FUSHdr>{}{}{}</FUSHdr><FUSBody><Put>{put}</Put><Get>{}{get_tag}</Get></FUSBody></FUSMsg>",
        text_node("ProtoVer", if legacy { "1.0" } else { "1" }),
        text_node("SessionID", "0"),
        text_node("MsgID", "1"),
        text_node("CmdID", "2"),
    )
}

/// Builds the XML request payload for download initialization endpoints.
pub fn create_binary_init(
    file_name: &str,
    nonce: &str,
    fw: Option<&str>,
    model_type: Option<&str>,
    region: &str,
    legacy: bool,
) -> String {
    let special = if legacy {
        let stem = file_name.split('.').next().unwrap_or(file_name);
        if stem.is_empty() {
            ""
        } else {
            let start = stem.len().saturating_sub(16 % stem.len());
            &stem[start..]
        }
    } else if file_name.len() >= 25 {
        &file_name[file_name.len() - 25..file_name.len() - 9]
    } else {
        ""
    };

    let mut hdr = text_node("ProtoVer", if legacy { "1.0" } else { "1" });
    if !legacy {
        hdr.push_str(&text_node("SessionID", "0"));
        hdr.push_str(&text_node("MsgID", "1"));
    }

    let mut put = data_node(
        if legacy {
            "BINARY_FILE_NAME"
        } else {
            "BINARY_NAME"
        },
        file_name,
    );
    if !legacy {
        if let Some(fw_str) = fw {
            put.push_str(&data_node("BINARY_SW_VERSION", fw_str));
        }
        put.push_str(&data_node("DEVICE_LOCAL_CODE", region));
        if let Some(mt) = model_type {
            put.push_str(&data_node("DEVICE_MODEL_TYPE", mt));
        }
    }
    put.push_str(&data_node("LOGIC_CHECK", &get_logic_check(special, nonce)));

    format!("<FUSMsg><FUSHdr>{hdr}</FUSHdr><FUSBody><Put>{put}</Put></FUSBody></FUSMsg>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logic_check_indexes_low_nibble() {
        assert_eq!(
            get_logic_check("0123456789ABCDEF", "\x00\x01\x0f\x10"),
            "01F0"
        );
    }

    #[test]
    fn binary_init_builds_expected_tags() {
        let xml = create_binary_init(
            "SM-S928B_1_20240220120000_abcd1234_fac.zip.enc4",
            "0123456789abcdef",
            Some("S928BXXU1AXB5/S928BOXM1AXB5/S928BXXU1AXB5/S928BXXU1AXB5"),
            Some("1"),
            "XID",
            false,
        );
        assert!(xml.contains(
            "<BINARY_NAME><Data>SM-S928B_1_20240220120000_abcd1234_fac.zip.enc4</Data></BINARY_NAME>"
        ));
        assert!(xml.contains("<DEVICE_LOCAL_CODE><Data>XID</Data></DEVICE_LOCAL_CODE>"));
        assert!(xml.contains("<LOGIC_CHECK><Data>"));
    }
}
