// SPDX-License-Identifier: MPL-2.0

use std::path::Path;

pub const MINIMUM_DISK_HEADROOM_BYTES: u64 = 1_073_741_824;

pub fn minimum_available_for_paths(first_directory: &Path, second_directory: &Path) -> Option<u64> {
    minimum_available(
        available_disk_bytes(first_directory),
        available_disk_bytes(second_directory),
    )
}

fn minimum_available(first: Option<u64>, second: Option<u64>) -> Option<u64> {
    Some(first?.min(second?))
}

#[cfg(windows)]
fn available_disk_bytes(directory: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;

    let wide_path: Vec<u16> = directory
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut available_bytes = 0u64;

    // SAFETY: wide_path is NUL-terminated and the output pointer is writable.
    if unsafe {
        GetDiskFreeSpaceExW(
            wide_path.as_ptr(),
            &mut available_bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        None
    } else {
        Some(available_bytes)
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetDiskFreeSpaceExW(
        directory_name: *const u16,
        free_bytes_available_to_caller: *mut u64,
        total_number_of_bytes: *mut u64,
        total_number_of_free_bytes: *mut u64,
    ) -> i32;
}

#[cfg(target_os = "linux")]
fn unsigned_to_u64<T>(value: T) -> Option<u64>
where
    T: TryInto<u64>,
{
    value.try_into().ok()
}

#[cfg(target_os = "linux")]
fn available_disk_bytes(directory: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let path = CString::new(directory.as_os_str().as_bytes()).ok()?;
    let mut information = std::mem::MaybeUninit::<libc::statvfs>::uninit();

    // SAFETY: path is NUL-terminated and information points to writable statvfs storage.
    if unsafe { libc::statvfs(path.as_ptr(), information.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: statvfs initialized information when it returned success.
    let information = unsafe { information.assume_init() };
    let block_size = if information.f_frsize > 0 {
        information.f_frsize
    } else {
        information.f_bsize
    };
    let available_blocks = unsigned_to_u64(information.f_bavail)?;
    let block_size = unsigned_to_u64(block_size)?;
    available_blocks.checked_mul(block_size)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn available_disk_bytes(_directory: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_filesystems_use_the_lower_available_space_and_fail_closed() {
        assert_eq!(minimum_available(Some(9_000), Some(4_000)), Some(4_000));
        assert_eq!(minimum_available(Some(9_000), None), None);
        assert_eq!(minimum_available(None, Some(4_000)), None);
    }

    #[test]
    fn reads_available_space_for_an_existing_directory() {
        assert!(available_disk_bytes(&std::env::temp_dir()).is_some());
    }
}
