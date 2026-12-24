//! Windows Portable Devices (WPD/MTP) fallback enumeration and PnP path parsers.

#[cfg(windows)]
mod com;
#[cfg(windows)]
mod windows;

use crate::device::types::ConnectedSamsungDevice;

/// Extracts the USB hardware serial segment from a Windows WPD PnP path.
///
/// Rejects composite interface IDs containing `&`.
pub fn parse_usb_serial_from_pnp_id(pnp_id: &str) -> Option<String> {
    let seg = pnp_id.split('#').nth(2)?.trim();
    (!seg.is_empty() && !seg.contains('&')).then(|| seg.to_ascii_uppercase())
}

/// Converts a WPD interface path into a Windows PnP device instance ID (`USB\VID_...\INST`).
pub fn pnp_interface_path_to_instance_id(pnp_path: &str) -> Option<String> {
    let trimmed = pnp_path
        .trim()
        .trim_start_matches(r"\\?\")
        .trim_start_matches(r"\\.\");
    let mut parts = trimmed.split('#');
    let (bus, hw, inst) = (
        parts.next()?.trim(),
        parts.next()?.trim(),
        parts.next()?.trim(),
    );
    if bus.is_empty() || hw.is_empty() || inst.is_empty() {
        return None;
    }
    Some(format!("{bus}\\{hw}\\{inst}").to_ascii_uppercase())
}

/// Extracts the USB serial segment from a PnP instance ID (`USB\VID_...\SERIAL`).
pub fn parse_usb_serial_from_instance_id(instance_id: &str) -> Option<String> {
    let seg = instance_id.trim().split('\\').nth(2)?.trim();
    (!seg.is_empty() && !seg.contains('&')).then(|| seg.to_ascii_uppercase())
}

/// Identifies Samsung devices from WPD manufacturer, model prefix, or USB VID (`04E8`).
pub fn is_samsung_wpd_device(manufacturer: &str, model: &str, pnp_id: &str) -> bool {
    let mfg = manufacturer.trim().to_ascii_lowercase();
    let mdl = model.trim().to_ascii_uppercase();
    let pnp = pnp_id.to_ascii_lowercase();
    mfg.contains("samsung")
        || pnp.contains("vid_04e8")
        || ["SM-", "GT-", "SCH-", "SGH-", "SPH-", "SC-"]
            .iter()
            .any(|prefix| mdl.starts_with(prefix))
}

/// Enumerates connected Samsung MTP/WPD devices on Windows; returns empty on other platforms.
pub fn scan_wpd_samsung_devices() -> Vec<ConnectedSamsungDevice> {
    #[cfg(windows)]
    {
        windows::scan()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_usb_serial_and_rejects_composite_segments() {
        let pnp = r"\\?\usb#vid_04e8&pid_6865#rrgyc063qzr#{6ac27878-a6fa-4155-ba85-f98f491d4f33}";
        assert_eq!(
            parse_usb_serial_from_pnp_id(pnp).as_deref(),
            Some("RRGYC063QZR")
        );

        let composite = concat!(
            r"\\?\usb#vid_04e8&pid_6860&ms_comp_mtp&samsung_android#",
            r"7&308dbb24&1&0000#{6ac27878-a6fa-4155-ba85-f98f491d4f33}",
        );
        assert_eq!(parse_usb_serial_from_pnp_id(composite), None);
        assert_eq!(
            pnp_interface_path_to_instance_id(composite).as_deref(),
            Some(r"USB\VID_04E8&PID_6860&MS_COMP_MTP&SAMSUNG_ANDROID\7&308DBB24&1&0000")
        );
        assert_eq!(
            parse_usb_serial_from_instance_id(r"USB\VID_04E8&PID_6860\rrgyc063qzr").as_deref(),
            Some("RRGYC063QZR")
        );
        assert_eq!(
            parse_usb_serial_from_instance_id(r"USB\VID_04E8&PID_6860\7&308DBB24&1&0000"),
            None
        );
    }

    #[test]
    fn recognizes_samsung_wpd_devices() {
        assert!(is_samsung_wpd_device("samsung", "SM-S921B", ""));
        assert!(is_samsung_wpd_device(
            "",
            "Unknown",
            r"\\?\usb#vid_04e8&pid_6865#abc"
        ));
        assert!(!is_samsung_wpd_device(
            "Google",
            "Pixel 9",
            r"\\?\usb#vid_18d1#xyz"
        ));
    }
}
