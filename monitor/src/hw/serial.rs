//! Read-only enumeration. Hardware access belongs exclusively to businessd.
#[cfg(not(windows))]
pub fn ports() -> Vec<String> {
    Vec::new()
}
#[cfg(windows)]
pub use imp::ports;
#[cfg(windows)]
mod imp {
    #![allow(non_snake_case, clippy::upper_case_acronyms)]
    use std::ffi::c_void;
    type HKEY = *mut c_void;
    type DWORD = u32;
    const HKEY_LOCAL_MACHINE: HKEY = 0x8000_0002u32 as i32 as isize as HKEY;
    pub const KEY_READ: DWORD = 0x2_0019;
    pub const ERROR_SUCCESS: i32 = 0;
    pub const ERROR_NO_MORE_ITEMS: i32 = 259;
    pub const REG_SZ: DWORD = 1;

    #[cfg_attr(windows, link(name = "advapi32"))]
    unsafe extern "system" {
        pub fn RegOpenKeyExW(
            key: HKEY,
            subkey: *const u16,
            options: DWORD,
            sam: DWORD,
            result: *mut HKEY,
        ) -> i32;
        pub fn RegEnumValueW(
            key: HKEY,
            index: DWORD,
            name: *mut u16,
            name_len: *mut DWORD,
            reserved: *mut DWORD,
            kind: *mut DWORD,
            data: *mut u8,
            data_len: *mut DWORD,
        ) -> i32;
        pub fn RegCloseKey(key: HKEY) -> i32;
    }

    /// NUL-terminated UTF-16 for W APIs (portable: no std::os::windows needed).
    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// COM ports listed under HKLM\HARDWARE\DEVICEMAP\SERIALCOMM, numerically sorted.
    pub fn ports() -> Vec<String> {
        let mut out = Vec::new();
        let mut key: HKEY = std::ptr::null_mut();
        let path = wide("HARDWARE\\DEVICEMAP\\SERIALCOMM");
        // SAFETY: read-only open of a well-known key.
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut key) }
            != ERROR_SUCCESS
        {
            return out;
        }
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut data = [0u8; 512];
            let (mut name_len, mut data_len, mut kind) =
                (name.len() as u32, data.len() as u32, 0u32);
            // SAFETY: buffers and their lengths are valid for the call.
            let code = unsafe {
                RegEnumValueW(
                    key,
                    index,
                    name.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null_mut(),
                    &mut kind,
                    data.as_mut_ptr(),
                    &mut data_len,
                )
            };
            if code == ERROR_NO_MORE_ITEMS {
                break;
            }
            if code == ERROR_SUCCESS && kind == REG_SZ && data_len as usize <= data.len() {
                let units: Vec<u16> = data[..data_len as usize]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .take_while(|u| *u != 0)
                    .collect();
                out.push(String::from_utf16_lossy(&units));
            }
        }
        // SAFETY: key was opened above.
        unsafe { RegCloseKey(key) };
        out.sort_by_key(|p| {
            p.trim_start_matches("COM")
                .parse::<u32>()
                .unwrap_or(u32::MAX)
        });
        out.dedup();
        out
    }
}
