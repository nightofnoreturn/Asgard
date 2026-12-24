//! Low-level Windows COM GUIDs, FFI bindings, and RAII guards for WPD enumeration.

use std::ffi::c_void;
use std::ptr::null_mut;

pub(crate) const CLSCTX_INPROC_SERVER: u32 = 0x1;
const COINIT_MULTITHREADED: u32 = 0x0;
const RPC_E_CHANGED_MODE: i32 = 0x8001_0106u32 as i32;

pub(crate) const VT_I4: u16 = 3;
pub(crate) const VT_UI1: u16 = 17;
pub(crate) const VT_UI2: u16 = 18;
pub(crate) const VT_UI4: u16 = 19;
pub(crate) const VT_LPWSTR: u16 = 31;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Guid {
    pub(crate) data1: u32,
    pub(crate) data2: u16,
    pub(crate) data3: u16,
    pub(crate) data4: [u8; 8],
}

impl Guid {
    pub(crate) const fn new(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Self {
        Self {
            data1,
            data2,
            data3,
            data4,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct PropertyKey {
    pub(crate) fmtid: Guid,
    pub(crate) pid: u32,
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct PropVariant {
    pub(crate) vt: u16,
    pub(crate) reserved1: u16,
    pub(crate) reserved2: u16,
    pub(crate) reserved3: u16,
    pub(crate) data: [usize; 2],
}

pub(crate) const CLSID_PORTABLE_DEVICE_MANAGER: Guid = Guid::new(
    0x0af1_0cec,
    0x2ecd,
    0x4b92,
    [0x95, 0x81, 0x34, 0xf6, 0xae, 0x06, 0x37, 0xf3],
);
pub(crate) const IID_IPORTABLE_DEVICE_MANAGER: Guid = Guid::new(
    0xa156_7595,
    0x4c2f,
    0x4574,
    [0xa6, 0xfa, 0xec, 0xef, 0x91, 0x7b, 0x9a, 0x40],
);
pub(crate) const CLSID_PORTABLE_DEVICE: Guid = Guid::new(
    0x728a_21c5,
    0x3d9e,
    0x48d7,
    [0x98, 0x10, 0x86, 0x48, 0x48, 0xf0, 0xf4, 0x04],
);
pub(crate) const IID_IPORTABLE_DEVICE: Guid = Guid::new(
    0x625e_2df8,
    0x6392,
    0x4cf0,
    [0x9a, 0xd1, 0x3c, 0xfa, 0x5f, 0x17, 0x77, 0x5c],
);
pub(crate) const CLSID_PORTABLE_DEVICE_VALUES: Guid = Guid::new(
    0x0c15_d503,
    0xd017,
    0x47ce,
    [0x90, 0x16, 0x7b, 0x3f, 0x97, 0x87, 0x21, 0xcc],
);
pub(crate) const IID_IPORTABLE_DEVICE_VALUES: Guid = Guid::new(
    0x6848_f6f2,
    0x3155,
    0x4f86,
    [0xb6, 0xf5, 0x26, 0x3e, 0xee, 0xab, 0x31, 0x43],
);
pub(crate) const WPD_CLIENT_INFO_FMTID: Guid = Guid::new(
    0x204d_9f0c,
    0x2292,
    0x4080,
    [0x9f, 0x42, 0x40, 0x66, 0x4e, 0x70, 0xf8, 0x59],
);
pub(crate) const WPD_DEVICE_PROPS_FMTID: Guid = Guid::new(
    0x26d4_979a,
    0xe643,
    0x4626,
    [0x9e, 0x2b, 0x73, 0x6d, 0xc0, 0xc9, 0x2f, 0xdc],
);
pub(crate) const WPD_OBJECT_PROPS_FMTID: Guid = Guid::new(
    0xef6b_490d,
    0x5cd8,
    0x437a,
    [0xaf, 0xfc, 0xda, 0x8b, 0x60, 0xee, 0x4a, 0x3c],
);

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const Guid,
        p_unk_outer: *mut c_void,
        dw_cls_context: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
    pub(crate) fn CoTaskMemFree(pv: *mut c_void);
    pub(crate) fn PropVariantClear(pvar: *mut PropVariant) -> i32;
}

#[link(name = "cfgmgr32")]
unsafe extern "system" {
    pub(crate) fn CM_Locate_DevNodeW(
        pdn_dev_inst: *mut u32,
        p_device_id: *const u16,
        ul_flags: u32,
    ) -> u32;
    pub(crate) fn CM_Get_Parent(pdn_dev_inst: *mut u32, dn_dev_inst: u32, ul_flags: u32) -> u32;
    pub(crate) fn CM_Get_Device_IDW(
        dn_dev_inst: u32,
        buffer: *mut u16,
        buffer_len: u32,
        ul_flags: u32,
    ) -> u32;
}

pub(crate) struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    pub(crate) fn init_multithreaded() -> Option<Self> {
        let hr = unsafe { CoInitializeEx(null_mut(), COINIT_MULTITHREADED) };
        if hr >= 0 {
            Some(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Some(Self {
                should_uninit: false,
            })
        } else {
            None
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

pub(crate) struct ComPtr(pub(crate) *mut c_void);

impl Drop for ComPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    vtable_entry(self.0, 2);
                let _ = release(self.0);
            }
        }
    }
}

pub(crate) unsafe fn vtable_entry<T: Copy>(obj: *mut c_void, slot: usize) -> T {
    unsafe {
        let vtbl = *(obj as *const *const usize);
        std::ptr::read(vtbl.add(slot).cast::<T>())
    }
}

pub(crate) unsafe fn co_create(clsid: &Guid, iid: &Guid) -> Option<ComPtr> {
    let mut ptr: *mut c_void = null_mut();
    let hr = unsafe { CoCreateInstance(clsid, null_mut(), CLSCTX_INPROC_SERVER, iid, &mut ptr) };
    (hr >= 0 && !ptr.is_null()).then_some(ComPtr(ptr))
}

pub(crate) fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) unsafe fn wide_ptr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    unsafe {
        while len < 4096 && *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
            .trim()
            .to_owned()
    }
}
