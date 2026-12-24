//! Windows Portable Devices (WPD) enumeration using isolated COM helpers.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use super::com::{
    CLSID_PORTABLE_DEVICE, CLSID_PORTABLE_DEVICE_MANAGER, CLSID_PORTABLE_DEVICE_VALUES,
    CM_Get_Device_IDW, CM_Get_Parent, CM_Locate_DevNodeW, CoTaskMemFree, ComGuard, ComPtr,
    IID_IPORTABLE_DEVICE, IID_IPORTABLE_DEVICE_MANAGER, IID_IPORTABLE_DEVICE_VALUES, PropVariant,
    PropVariantClear, PropertyKey, VT_I4, VT_LPWSTR, VT_UI1, VT_UI2, VT_UI4, WPD_CLIENT_INFO_FMTID,
    WPD_DEVICE_PROPS_FMTID, WPD_OBJECT_PROPS_FMTID, co_create, to_wide_null, vtable_entry,
    wide_ptr_to_string,
};
use super::{
    is_samsung_wpd_device, parse_usb_serial_from_instance_id, parse_usb_serial_from_pnp_id,
    pnp_interface_path_to_instance_id,
};
use crate::device::types::{AdbTransport, ConnectedSamsungDevice, DeviceConnectionMode};
use crate::meta::APP_NAME;

#[derive(Default)]
struct RawWpdProps {
    friendly_name: String,
    sync_partner: String,
    manufacturer: String,
    model: String,
    object_name: String,
    firmware_build: Option<String>,
    battery_percent: Option<u8>,
    serial: Option<String>,
}

/// Enumerates connected Samsung MTP/WPD devices using Windows COM interfaces.
pub fn scan() -> Vec<ConnectedSamsungDevice> {
    let Some(_com) = ComGuard::init_multithreaded() else {
        return Vec::new();
    };
    let Some(manager) =
        (unsafe { co_create(&CLSID_PORTABLE_DEVICE_MANAGER, &IID_IPORTABLE_DEVICE_MANAGER) })
    else {
        return Vec::new();
    };
    enumerate_wpd_device_ids(&manager)
        .into_iter()
        .filter_map(|pnp_id| read_samsung_device_props(&pnp_id))
        .collect()
}

fn enumerate_wpd_device_ids(manager: &ComPtr) -> Vec<String> {
    unsafe {
        type GetDevicesFn = unsafe extern "system" fn(*mut c_void, *mut *mut u16, *mut u32) -> i32;
        let get_devices: GetDevicesFn = vtable_entry(manager.0, 3);
        let mut count: u32 = 0;
        if get_devices(manager.0, null_mut(), &mut count) < 0 || count == 0 {
            return Vec::new();
        }
        let mut raw_ids = vec![null_mut(); count as usize];
        let hr = get_devices(manager.0, raw_ids.as_mut_ptr(), &mut count);
        let mut ids = Vec::with_capacity(count as usize);
        for raw in raw_ids {
            if !raw.is_null() {
                if hr >= 0 {
                    let s = wide_ptr_to_string(raw);
                    if !s.is_empty() {
                        ids.push(s);
                    }
                }
                CoTaskMemFree(raw.cast());
            }
        }
        ids
    }
}

unsafe fn open_device_values(pnp_id: &str) -> Option<ComPtr> {
    unsafe {
        let device = co_create(&CLSID_PORTABLE_DEVICE, &IID_IPORTABLE_DEVICE)?;
        let client_info = co_create(&CLSID_PORTABLE_DEVICE_VALUES, &IID_IPORTABLE_DEVICE_VALUES)?;
        type SetStringFn =
            unsafe extern "system" fn(*mut c_void, *const PropertyKey, *const u16) -> i32;
        let set_string: SetStringFn = vtable_entry(client_info.0, 7);
        let name_key = PropertyKey {
            fmtid: WPD_CLIENT_INFO_FMTID,
            pid: 2,
        };
        let app_name = to_wide_null(APP_NAME);
        let _ = set_string(client_info.0, &name_key, app_name.as_ptr());

        type OpenFn = unsafe extern "system" fn(*mut c_void, *const u16, *mut c_void) -> i32;
        let open: OpenFn = vtable_entry(device.0, 3);
        if open(device.0, to_wide_null(pnp_id).as_ptr(), client_info.0) < 0 {
            return None;
        }

        type PtrFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
        let mut content_ptr = null_mut();
        let content_fn: PtrFn = vtable_entry(device.0, 5);
        if content_fn(device.0, &mut content_ptr) < 0 || content_ptr.is_null() {
            return None;
        }
        let content = ComPtr(content_ptr);

        let mut props_ptr = null_mut();
        let props_fn: PtrFn = vtable_entry(content.0, 4);
        if props_fn(content.0, &mut props_ptr) < 0 || props_ptr.is_null() {
            return None;
        }
        let props = ComPtr(props_ptr);

        type GetValuesFn = unsafe extern "system" fn(
            *mut c_void,
            *const u16,
            *const c_void,
            *mut *mut c_void,
        ) -> i32;
        let get_values: GetValuesFn = vtable_entry(props.0, 5);
        let mut vals_ptr = null_mut();
        let dev_obj = to_wide_null("DEVICE");
        if get_values(props.0, dev_obj.as_ptr(), null(), &mut vals_ptr) < 0 || vals_ptr.is_null() {
            return None;
        }
        Some(ComPtr(vals_ptr))
    }
}

unsafe fn extract_wpd_properties(vals: &ComPtr) -> Option<RawWpdProps> {
    unsafe {
        type GetCountFn = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
        type GetAtFn = unsafe extern "system" fn(
            *mut c_void,
            u32,
            *mut PropertyKey,
            *mut PropVariant,
        ) -> i32;
        let get_count: GetCountFn = vtable_entry(vals.0, 3);
        let get_at: GetAtFn = vtable_entry(vals.0, 4);
        let mut count: u32 = 0;
        if get_count(vals.0, &mut count) < 0 {
            return None;
        }

        let mut out = RawWpdProps::default();
        for i in 0..count {
            let mut key = PropertyKey::default();
            let mut pv = PropVariant::default();
            if get_at(vals.0, i, &mut key, &mut pv) >= 0 {
                if key.fmtid == WPD_DEVICE_PROPS_FMTID {
                    apply_device_prop(&mut out, key.pid, &pv);
                } else if key.fmtid == WPD_OBJECT_PROPS_FMTID
                    && key.pid == 4
                    && pv.vt == VT_LPWSTR
                {
                    out.object_name = wide_ptr_to_string(pv.data[0] as *const u16);
                }
            }
            let _ = PropVariantClear(&mut pv);
        }
        Some(out)
    }
}

unsafe fn apply_device_prop(out: &mut RawWpdProps, pid: u32, pv: &PropVariant) {
    unsafe {
        match pid {
            2 if pv.vt == VT_LPWSTR => {
                out.sync_partner = wide_ptr_to_string(pv.data[0] as *const u16);
            }
            3 if pv.vt == VT_LPWSTR => {
                let fw = wide_ptr_to_string(pv.data[0] as *const u16).to_ascii_uppercase();
                if !fw.is_empty() {
                    out.firmware_build = Some(fw);
                }
            }
            4 => {
                let raw = match pv.vt {
                    VT_UI4 => Some(pv.data[0] as u32),
                    VT_I4 => u32::try_from((pv.data[0] as u32) as i32).ok(),
                    VT_UI2 => Some(u32::from(pv.data[0] as u16)),
                    VT_UI1 => Some(u32::from(pv.data[0] as u8)),
                    _ => None,
                };
                if let Some(lvl) = raw {
                    out.battery_percent = Some(lvl.min(100) as u8);
                }
            }
            7 if pv.vt == VT_LPWSTR => {
                out.manufacturer = wide_ptr_to_string(pv.data[0] as *const u16);
            }
            8 if pv.vt == VT_LPWSTR => {
                out.model = wide_ptr_to_string(pv.data[0] as *const u16).to_ascii_uppercase();
            }
            9 if pv.vt == VT_LPWSTR => {
                let s = wide_ptr_to_string(pv.data[0] as *const u16).to_ascii_uppercase();
                if !s.is_empty() {
                    out.serial = Some(s);
                }
            }
            12 if pv.vt == VT_LPWSTR => {
                out.friendly_name = wide_ptr_to_string(pv.data[0] as *const u16);
            }
            _ => {}
        }
    }
}

fn read_samsung_device_props(pnp_id: &str) -> Option<ConnectedSamsungDevice> {
    let vals = unsafe { open_device_values(pnp_id)? };
    let mut props = unsafe { extract_wpd_properties(&vals)? };
    if props.model.is_empty() && !props.object_name.is_empty() {
        props.model = props.object_name.to_ascii_uppercase();
    }
    if props.friendly_name.is_empty() {
        props.friendly_name = props.sync_partner;
    }
    if props.model.is_empty() || !is_samsung_wpd_device(&props.manufacturer, &props.model, pnp_id) {
        return None;
    }
    let usb_serial =
        parse_usb_serial_from_pnp_id(pnp_id).or_else(|| resolve_parent_usb_serial(pnp_id));
    Some(ConnectedSamsungDevice {
        device_id: pnp_id.to_owned(),
        connection_mode: DeviceConnectionMode::UsbStandard,
        transport: AdbTransport::Usb,
        friendly_name: props.friendly_name,
        manufacturer: props.manufacturer,
        model: props.model,
        serial: props.serial,
        usb_serial,
        firmware_build: props.firmware_build,
        battery_percent: props.battery_percent,
        ..ConnectedSamsungDevice::default()
    })
}

fn resolve_parent_usb_serial(pnp_interface_path: &str) -> Option<String> {
    let inst = pnp_interface_path_to_instance_id(pnp_interface_path)?;
    let wide_inst = to_wide_null(&inst);
    let mut cur: u32 = 0;
    if unsafe { CM_Locate_DevNodeW(&mut cur, wide_inst.as_ptr(), 0) } != 0 {
        return None;
    }
    for _ in 0..3 {
        let mut parent: u32 = 0;
        if unsafe { CM_Get_Parent(&mut parent, cur, 0) } != 0 {
            break;
        }
        let mut buf = [0u16; 512];
        if unsafe { CM_Get_Device_IDW(parent, buf.as_mut_ptr(), buf.len() as u32, 0) } == 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let parent_id = String::from_utf16_lossy(&buf[..end]);
            if let Some(sn) = parse_usb_serial_from_instance_id(&parent_id) {
                return Some(sn);
            }
        }
        cur = parent;
    }
    None
}
