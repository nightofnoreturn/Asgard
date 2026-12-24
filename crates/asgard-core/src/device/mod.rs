//! Device models, snapshots, ADB bridge, wireless pairing, and WPD fallback.

pub mod adb;
pub mod merge;
pub mod telemetry;
pub mod types;
pub mod wireless;
pub mod wpd;

pub use adb::adb_reboot_download;
pub use merge::scan_connected_samsung_devices;
pub use types::{
    AdbDeviceListEntry, AdbMdnsService, AdbTransport, BatteryStatus, ConnectedSamsungDevice,
    DeviceConnectionMode, DownloadModeSnapshot, extract_color_code_from_product_code,
    extract_serial_from_mdns_instance, infer_transport_from_serial, is_samsung_device,
};
pub use wireless::{
    adb_pair_and_connect_wireless, generate_adb_qr_session, list_adb_mdns_services,
};
