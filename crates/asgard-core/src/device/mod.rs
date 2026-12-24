//! Device models, snapshots, and bridge submodules.

pub mod types;

pub use types::{
    AdbDeviceListEntry, AdbMdnsService, AdbTransport, BatteryStatus, ConnectedSamsungDevice,
    DeviceConnectionMode, DownloadModeSnapshot, extract_color_code_from_product_code,
    extract_serial_from_mdns_instance, infer_transport_from_serial, is_samsung_device,
};
