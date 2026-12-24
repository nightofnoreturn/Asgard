//! Parsers for `version.xml` history and localized changelog HTML documents.

use roxmltree::Document;
use serde::{Deserialize, Serialize};

use crate::history::HistoryItem;
use crate::history::build::{build_from_fw, normalize_firmware};

pub(crate) const DOC_DOMAIN: &str = "https://doc.samsungmobile.com";

/// Preferred language when fetching firmware changelogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ChangelogLang {
    #[default]
    English,
    Korean,
    Indonesian,
}

impl ChangelogLang {
    fn preferred_codes(self) -> &'static [&'static str] {
        match self {
            Self::English => &["EN"],
            Self::Korean => &["KO", "KR", "EN"],
            Self::Indonesian => &["ID", "IN", "EN"],
        }
    }
}

/// Changelog entry for a single firmware build.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Changelog {
    pub firmware: String,
    pub android_ver: Option<String>,
    pub rel_date: Option<String>,
    pub sec_patch: Option<String>,
    pub notes: Option<String>,
}

/// Parses `<latest>` and `<upgrade><value>` entries from `version.xml`.
pub fn parse_version_xml_history(xml: &str) -> Vec<HistoryItem> {
    let Ok(doc) = Document::parse(xml) else {
        return Vec::new();
    };
    let Some(version_node) = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "version")
    else {
        return Vec::new();
    };

    let mut items = Vec::new();
    if let Some(latest) = version_node
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "latest")
    {
        let fw = normalize_firmware(latest.text().unwrap_or_default());
        if !fw.is_empty() {
            items.push(HistoryItem {
                build: build_from_fw(&fw),
                firmware: fw,
                date: None,
                android_version: latest.attribute("o").map(ToOwned::to_owned),
                one_ui_version: None,
                changelog: None,
            });
        }
    }

    if let Some(upgrade) = version_node
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "upgrade")
    {
        let mut hist: Vec<HistoryItem> = upgrade
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "value")
            .filter_map(|val| {
                let fw = normalize_firmware(val.text().unwrap_or_default());
                (!fw.is_empty()).then(|| HistoryItem {
                    build: build_from_fw(&fw),
                    firmware: fw,
                    date: None,
                    android_version: None,
                    one_ui_version: None,
                    changelog: None,
                })
            })
            .collect();
        hist.sort_by(|a, b| suffix_key(&b.firmware).cmp(suffix_key(&a.firmware)));
        items.extend(hist);
    }
    items
}

fn suffix_key(fw: &str) -> &str {
    let start = fw.len().saturating_sub(4);
    if fw.is_char_boundary(start) {
        &fw[start..]
    } else {
        fw
    }
}

fn resolve_doc_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else if let Some(rest) = trimmed.strip_prefix("../../") {
        format!("{DOC_DOMAIN}/{rest}")
    } else if trimmed.starts_with('/') {
        format!("{DOC_DOMAIN}{trimmed}")
    } else {
        format!("{DOC_DOMAIN}/{trimmed}")
    }
}

fn extract_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    for quote in ['\'', '"'] {
        let needle = format!("{attr}={quote}");
        if let Some(pos) = tag.find(&needle) {
            let start = pos + needle.len();
            if let Some(end) = tag[start..].find(quote) {
                return Some(&tag[start..start + end]);
            }
        }
    }
    None
}

/// Extracts the localized changelog iframe URL from `doc.html`.
pub fn parse_changelog_doc_url(html: &str, lang: ChangelogLang) -> Option<String> {
    let mut options: Vec<(String, String)> = Vec::new();
    if let Some(sel_start) = html
        .find("id='sel_lang_hidden'")
        .or_else(|| html.find("id=\"sel_lang_hidden\""))
    {
        let tail = &html[sel_start..];
        let select_block = &tail[..tail.find("</select>").unwrap_or(tail.len())];
        let mut cursor = 0usize;
        while let Some(opt_rel) = select_block[cursor..].find("<option") {
            let opt_start = cursor + opt_rel;
            let Some(tag_end_rel) = select_block[opt_start..].find('>') else {
                break;
            };
            let tag = &select_block[opt_start..opt_start + tag_end_rel + 1];
            let content_start = opt_start + tag_end_rel + 1;
            let Some(close_rel) = select_block[content_start..].find("</option>") else {
                break;
            };
            let text = select_block[content_start..content_start + close_rel].trim();
            if let Some(code) = extract_attr(tag, "value")
                && !text.is_empty()
            {
                options.push((code.trim().to_ascii_uppercase(), text.to_owned()));
            }
            cursor = content_start + close_rel + "</option>".len();
        }
    }

    for pref in lang.preferred_codes() {
        if let Some((_, url)) = options.iter().find(|(code, _)| code == pref) {
            return Some(resolve_doc_url(url));
        }
    }
    if let Some(dflt_pos) = html
        .find("id='dflt_page'")
        .or_else(|| html.find("id=\"dflt_page\""))
    {
        let start = html[..dflt_pos].rfind('<').unwrap_or(dflt_pos);
        if let Some(end_rel) = html[start..].find('>')
            && let Some(url) = extract_attr(&html[start..start + end_rel + 1], "value")
            && !url.trim().is_empty()
        {
            return Some(resolve_doc_url(url));
        }
    }
    options.first().map(|(_, url)| resolve_doc_url(url))
}

/// Parses build entries and notes from a changelog HTML document.
pub fn parse_changelogs_html(html: &str) -> Vec<Changelog> {
    let mut result = Vec::new();
    let mut cursor = 0usize;
    while let Some(row_rel) = find_row_div(&html[cursor..]) {
        let row_start = cursor + row_rel;
        let next_row = find_row_div(&html[row_start + 4..]).map(|o| row_start + 4 + o);
        let section_end = next_row.unwrap_or(html.len());
        let section = &html[row_start..section_end];
        let cols = extract_col_values(section);
        if cols.len() >= 3 {
            let build = cols[0].trim().to_owned();
            if !build.is_empty() {
                result.push(Changelog {
                    firmware: build,
                    android_ver: non_empty(cols[1].trim()),
                    rel_date: non_empty(cols[2].trim()),
                    sec_patch: cols.get(3).and_then(|s| non_empty(s.trim())),
                    notes: extract_notes_span(section),
                });
            }
        }
        cursor = section_end;
    }
    result
}

fn non_empty(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_owned())
}

fn find_row_div(slice: &str) -> Option<usize> {
    let mut pos = 0usize;
    while let Some(rel) = slice[pos..].find("<div") {
        let idx = pos + rel;
        let Some(end_rel) = slice[idx..].find('>') else {
            break;
        };
        let tag = &slice[idx..idx + end_rel + 1];
        if extract_attr(tag, "class").is_some_and(|c| c.split_whitespace().any(|t| t == "row")) {
            return Some(idx);
        }
        pos = idx + end_rel + 1;
    }
    None
}

fn extract_col_values(section: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = section[pos..].find("<div") {
        let idx = pos + rel;
        let Some(end_rel) = section[idx..].find('>') else {
            break;
        };
        let tag = &section[idx..idx + end_rel + 1];
        let content_start = idx + end_rel + 1;
        if extract_attr(tag, "class")
            .is_some_and(|c| c.split_whitespace().any(|t| t.starts_with("col-md-")))
            && let Some(close_rel) = section[content_start..].find("</div>")
        {
            let clean = html_to_plain_text(&section[content_start..content_start + close_rel]);
            let val = clean
                .split_once(':')
                .map(|(_, right)| right.trim().to_owned())
                .unwrap_or_else(|| clean.trim().to_owned());
            values.push(val);
            pos = content_start + close_rel + "</div>".len();
            continue;
        }
        pos = content_start;
    }
    values
}

fn extract_notes_span(section: &str) -> Option<String> {
    let span_pos = section.find("<span")?;
    let tag_end = section[span_pos..].find('>')? + span_pos;
    let body_start = tag_end + 1;
    let body_end = section[body_start..].find("</span>")? + body_start;
    non_empty(html_to_plain_text(&section[body_start..body_end]).trim())
}

fn html_to_plain_text(raw: &str) -> String {
    let mut with_breaks = String::with_capacity(raw.len());
    let mut i = 0usize;
    while i < raw.len() {
        if raw.as_bytes()[i] == b'<'
            && let Some(close_rel) = raw[i..].find('>')
        {
            let tag = raw[i + 1..i + close_rel].trim().to_ascii_lowercase();
            if tag.starts_with("br") || tag == "/p" || tag == "/li" || tag == "/div" {
                with_breaks.push('\n');
            } else if tag == "li" || tag.starts_with("li ") {
                with_breaks.push_str("\n• ");
            }
            i += close_rel + 1;
            continue;
        }
        if let Some(ch) = raw[i..].chars().next() {
            with_breaks.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    let decoded = decode_html_entities(&with_breaks);
    let mut lines: Vec<String> = Vec::new();
    let mut blank_run = 0usize;
    for line in decoded.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !lines.is_empty() {
                lines.push(String::new());
            }
        } else {
            blank_run = 0;
            lines.push(trimmed.to_owned());
        }
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

fn decode_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        if input.as_bytes()[i] == b'&'
            && let Some(semi_rel) = input[i..].find(';')
            && semi_rel <= 12
        {
            let entity = &input[i + 1..i + semi_rel];
            let replacement = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                "bull" => Some('•'),
                "ndash" => Some('–'),
                "mdash" => Some('—'),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = replacement {
                out.push(ch);
                i += semi_rel + 1;
                continue;
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_language_urls_and_changelogs_html() {
        let outer = r#"
        <select id='sel_lang_hidden'>
            <option value='KO'>../../SM-S928B/123/kor.html</option>
            <option value='EN'>../../SM-S928B/123/eng.html</option>
        </select>"#;
        assert_eq!(
            parse_changelog_doc_url(outer, ChangelogLang::Korean).as_deref(),
            Some("https://doc.samsungmobile.com/SM-S928B/123/kor.html")
        );

        let inner = r#"
        <div class='row'>
          <div class='col-md-3'><strong>Build Number : </strong>S928BXXU6EZJB</div>
          <div class='col-md-3'><strong>Android version : </strong>C(Android 17)</div>
          <div class='col-md-3'><strong>Release Date : </strong>2026-11-12</div>
          <div class='col-md-3'><strong>Security patch level : </strong>2026-10-05</div>
        </div>
        <div><span>• Stability<br>&amp; security fixes.</span></div>"#;
        let list = parse_changelogs_html(inner);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].firmware, "S928BXXU6EZJB");
        assert_eq!(
            list[0].notes.as_deref(),
            Some("• Stability\n& security fixes.")
        );
    }

    #[test]
    fn parses_version_xml_upgrade_history() {
        let xml = r#"<versioninfo><firmware><version>
          <latest o="17">S928BXXU6EZJB/S928BOLE6EZJB/S928BXXU6EZJB</latest>
          <upgrade>
            <value>S928BXXS4AYB7/S928BOLE4AYB7/S928BXXS4AYB7</value>
          </upgrade>
        </version></firmware></versioninfo>"#;
        let items = parse_version_xml_history(xml);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].build, "S928BXXU6EZJB");
        assert_eq!(items[0].android_version.as_deref(), Some("17"));
    }
}
