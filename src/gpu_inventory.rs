// SPDX-License-Identifier: MPL-2.0

use serde_json::{json, Value};

const MAX_DISPLAY_NAME_CHARS: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventoryStatus {
    Complete,
    Partial,
    Unavailable,
}

impl InventoryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MemoryObservation {
    pub kind: &'static str,
    pub bytes: Option<u64>,
    pub source: &'static str,
    pub scope: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Adapter {
    pub vendor_id: Option<u32>,
    pub device_id: Option<u32>,
    pub name: Option<String>,
    pub memory_observations: Vec<MemoryObservation>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Inventory {
    pub status: InventoryStatus,
    pub source: &'static str,
    pub adapters: Vec<Adapter>,
}

impl Inventory {
    pub fn unavailable(source: &'static str) -> Self {
        Self {
            status: InventoryStatus::Unavailable,
            source,
            adapters: Vec::new(),
        }
    }

    pub fn to_json(&self) -> Value {
        let adapters = self
            .adapters
            .iter()
            .map(|adapter| {
                let observations = adapter
                    .memory_observations
                    .iter()
                    .map(|observation| {
                        json!({
                            "kind": observation.kind,
                            "bytes": observation.bytes,
                            "source": observation.source,
                            "scope": observation.scope,
                        })
                    })
                    .collect::<Vec<_>>();
                json!({
                    "vendor_id": adapter.vendor_id,
                    "device_id": adapter.device_id,
                    "name": adapter.name,
                    "memory_observations": observations,
                })
            })
            .collect::<Vec<_>>();
        json!({
            "status": self.status.as_str(),
            "source": self.source,
            "adapters": adapters,
        })
    }
}

pub fn capture() -> Inventory {
    #[cfg(windows)]
    {
        windows::capture()
    }

    #[cfg(target_os = "linux")]
    {
        linux::capture()
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Inventory::unavailable("unsupported")
    }
}

fn sanitize_display_name(raw: &str) -> Option<String> {
    let value = raw
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_DISPLAY_NAME_CHARS)
        .collect::<String>();
    let value = value.trim().to_owned();
    (!value.is_empty()).then_some(value)
}

#[cfg(any(test, target_os = "linux"))]
mod linux {
    use super::{sanitize_display_name, Adapter, MemoryObservation};
    #[cfg(target_os = "linux")]
    use super::{Inventory, InventoryStatus};
    use std::ffi::OsStr;
    #[cfg(test)]
    use std::ffi::OsString;
    use std::fs::{self, File};
    use std::io::Read;
    #[cfg(test)]
    use std::io::Write;
    use std::path::Path;
    #[cfg(test)]
    use std::path::PathBuf;

    const SOURCE: &str = "linux_drm_sysfs";
    const MAX_ATTRIBUTE_BYTES: u64 = 256;
    #[cfg(target_os = "linux")]
    const CLASS_DRM: &str = "/sys/class/drm";
    #[cfg(target_os = "linux")]
    const SYS_DEVICES: &str = "/sys/devices";

    #[cfg(target_os = "linux")]
    pub fn capture() -> Inventory {
        collect_from_roots(Path::new(CLASS_DRM), Path::new(SYS_DEVICES))
    }

    #[cfg(target_os = "linux")]
    fn collect_from_roots(class_drm: &Path, sys_devices: &Path) -> Inventory {
        let entries = match fs::read_dir(class_drm) {
            Ok(entries) => entries,
            Err(_) => return Inventory::unavailable(SOURCE),
        };
        let devices_root = match fs::canonicalize(sys_devices) {
            Ok(path) => path,
            Err(_) => return Inventory::unavailable(SOURCE),
        };

        // Enumerate every kernel-reported card, allocating only as resources permit.
        // Non-card DRM entries do not consume inventory capacity.
        let mut directory_entries = Vec::new();
        let mut partial = false;
        for entry in entries {
            match entry {
                Ok(entry) => {
                    if !is_card_entry(&entry.file_name()) {
                        continue;
                    }
                    if directory_entries.try_reserve(1).is_err() {
                        partial = true;
                        break;
                    }
                    directory_entries.push(entry);
                }
                Err(_) => {
                    partial = true;
                    break;
                }
            }
        }
        directory_entries.sort_by_key(|entry| entry.file_name());

        let mut adapters = Vec::new();
        for entry in directory_entries {
            let device_link = entry.path().join("device");
            let device_root = match fs::canonicalize(&device_link) {
                Ok(path) if path.starts_with(&devices_root) => path,
                _ => {
                    partial = true;
                    continue;
                }
            };
            let (adapter, adapter_partial) = parse_linux_device(&device_root);
            partial |= adapter_partial;
            if adapters.try_reserve(1).is_err() {
                partial = true;
                break;
            }
            adapters.push(adapter);
        }

        Inventory {
            status: if partial {
                InventoryStatus::Partial
            } else {
                InventoryStatus::Complete
            },
            source: SOURCE,
            adapters,
        }
    }

    fn is_card_entry(name: &OsStr) -> bool {
        let Some(name) = name.to_str() else {
            return false;
        };
        name.strip_prefix("card").is_some_and(|suffix| {
            !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
        })
    }

    #[cfg(target_os = "linux")]
    fn parse_linux_device(device_root: &Path) -> (Adapter, bool) {
        let driver_name = fs::read_link(device_root.join("driver"))
            .ok()
            .and_then(|path| path.file_name().map(|name| name.to_os_string()));
        parse_linux_device_with_driver(
            device_root,
            driver_name.as_deref() == Some(OsStr::new("amdgpu")),
        )
    }

    fn parse_linux_device_with_driver(device_root: &Path, is_amdgpu: bool) -> (Adapter, bool) {
        let mut partial = false;
        let vendor_id = read_pci_id(&device_root.join("vendor"), &mut partial);
        let device_id = read_pci_id(&device_root.join("device"), &mut partial);
        let name = read_optional_text(&device_root.join("product_name"), &mut partial)
            .and_then(|value| sanitize_display_name(&value));

        let mut memory_observations = vec![
            observation("vram_capacity", None, "adapter_capacity"),
            observation("vram_driver_reported_use", None, "adapter_driver_use"),
            observation("visible_vram_capacity", None, "adapter_capacity"),
            observation(
                "visible_vram_driver_reported_use",
                None,
                "adapter_driver_use",
            ),
            observation("gtt_capacity", None, "adapter_capacity"),
            observation("gtt_driver_reported_use", None, "adapter_driver_use"),
        ];

        if is_amdgpu {
            for (index, file_name) in [
                "mem_info_vram_total",
                "mem_info_vram_used",
                "mem_info_vis_vram_total",
                "mem_info_vis_vram_used",
                "mem_info_gtt_total",
                "mem_info_gtt_used",
            ]
            .into_iter()
            .enumerate()
            {
                memory_observations[index].bytes =
                    read_optional_counter(&device_root.join(file_name), &mut partial);
            }
            validate_memory_pairs(&mut memory_observations, &mut partial);
        }

        (
            Adapter {
                vendor_id,
                device_id,
                name,
                memory_observations,
            },
            partial,
        )
    }

    fn observation(
        kind: &'static str,
        bytes: Option<u64>,
        scope: &'static str,
    ) -> MemoryObservation {
        MemoryObservation {
            kind,
            bytes,
            source: SOURCE,
            scope,
        }
    }

    fn read_pci_id(path: &Path, partial: &mut bool) -> Option<u32> {
        let text = read_optional_text(path, partial)?;
        match parse_pci_id(&text) {
            Some(value) => Some(value),
            None => {
                *partial = true;
                None
            }
        }
    }

    fn read_optional_counter(path: &Path, partial: &mut bool) -> Option<u64> {
        let text = read_optional_text(path, partial)?;
        match parse_counter(&text) {
            Some(value) => Some(value),
            None => {
                *partial = true;
                None
            }
        }
    }

    fn read_optional_text(path: &Path, partial: &mut bool) -> Option<String> {
        match read_attribute(path) {
            Ok(Some(bytes)) => match std::str::from_utf8(&bytes) {
                Ok(value) => Some(value.to_owned()),
                Err(_) => {
                    *partial = true;
                    None
                }
            },
            Ok(None) => None,
            Err(()) => {
                *partial = true;
                None
            }
        }
    }

    fn read_attribute(path: &Path) -> Result<Option<Vec<u8>>, ()> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(()),
        };
        if !metadata.file_type().is_file() {
            return Err(());
        }

        let file = File::open(path).map_err(|_| ())?;
        let mut bytes = Vec::with_capacity(MAX_ATTRIBUTE_BYTES as usize);
        file.take(MAX_ATTRIBUTE_BYTES)
            .read_to_end(&mut bytes)
            .map_err(|_| ())?;
        if bytes.len() as u64 >= MAX_ATTRIBUTE_BYTES {
            return Err(());
        }
        Ok(Some(bytes))
    }

    fn parse_pci_id(text: &str) -> Option<u32> {
        let value = text.trim().strip_prefix("0x")?;
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let parsed = u32::from_str_radix(value, 16).ok()?;
        (parsed <= u16::MAX.into()).then_some(parsed)
    }

    fn parse_counter(text: &str) -> Option<u64> {
        let value = text.trim();
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        value.parse::<u64>().ok()
    }

    fn validate_memory_pairs(observations: &mut [MemoryObservation], partial: &mut bool) {
        for (capacity_index, use_index) in [(0, 1), (2, 3), (4, 5)] {
            if let (Some(capacity), Some(used)) = (
                observations[capacity_index].bytes,
                observations[use_index].bytes,
            ) {
                if used > capacity {
                    observations[use_index].bytes = None;
                    *partial = true;
                }
            }
        }
    }

    #[cfg(test)]
    fn is_within_root(path: &Path, root: &Path) -> bool {
        path.starts_with(root)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::{SystemTime, UNIX_EPOCH};

        struct TestDirectory(PathBuf);

        impl TestDirectory {
            fn new() -> Self {
                let nonce = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("clock must be valid")
                    .as_nanos();
                let path = std::env::temp_dir()
                    .join(format!("nodecaliper-gpu-{}-{nonce}", std::process::id()));
                fs::create_dir(&path).expect("test directory must be new");
                Self(path)
            }
        }

        impl Drop for TestDirectory {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        fn write(device: &Path, name: &str, value: &str) {
            let mut file = File::create(device.join(name)).expect("fixture file must be created");
            file.write_all(value.as_bytes())
                .expect("fixture value must be written");
        }

        #[test]
        fn accepts_only_bounded_pci_ids_and_unsigned_byte_counters() {
            assert_eq!(parse_pci_id("0x1002\n"), Some(0x1002));
            assert_eq!(parse_pci_id("0x10000\n"), None);
            assert_eq!(parse_pci_id("1002\n"), None);
            assert_eq!(parse_counter("18446744073709551615\n"), Some(u64::MAX));
            for value in ["", "-1", "+1", "1 bytes", "18446744073709551616"] {
                assert_eq!(parse_counter(value), None, "{value}");
            }
        }

        #[test]
        fn reads_amdgpu_observations_and_preserves_source_scope() {
            let directory = TestDirectory::new();
            let device = directory.0.join("device");
            fs::create_dir(&device).unwrap();
            write(&device, "vendor", "0x1002\n");
            write(&device, "device", "0x1681\n");
            write(&device, "product_name", "Radeon Vega\n");
            write(&device, "mem_info_vram_total", "1073741824\n");
            write(&device, "mem_info_vram_used", "268435456\n");
            write(&device, "mem_info_vis_vram_total", "536870912\n");
            write(&device, "mem_info_vis_vram_used", "134217728\n");
            write(&device, "mem_info_gtt_total", "3221225472\n");
            write(&device, "mem_info_gtt_used", "67108864\n");
            let (adapter, partial) = parse_linux_device_with_driver(&device, true);
            let memory_observations = &adapter.memory_observations;
            assert_eq!(adapter.vendor_id, Some(0x1002));
            assert_eq!(adapter.device_id, Some(0x1681));
            assert_eq!(adapter.name.as_deref(), Some("Radeon Vega"));
            assert_eq!(memory_observations[0].bytes, Some(1_073_741_824));
            assert_eq!(memory_observations[1].bytes, Some(268_435_456));
            assert_eq!(memory_observations[0].source, SOURCE);
            assert_eq!(memory_observations[0].scope, "adapter_capacity");
            assert_eq!(memory_observations[1].scope, "adapter_driver_use");
            assert!(!partial);
        }

        #[test]
        fn rejects_driver_usage_above_capacity_and_oversized_attributes() {
            let directory = TestDirectory::new();
            let device = directory.0.join("device");
            fs::create_dir(&device).unwrap();
            write(&device, "vendor", "0x1002\n");
            write(&device, "device", "0x1681\n");
            write(&device, "mem_info_vram_total", "10\n");
            write(&device, "mem_info_vram_used", "11\n");
            write(
                &device,
                "too_long",
                &"1".repeat(MAX_ATTRIBUTE_BYTES as usize + 1),
            );

            let mut partial = false;
            let capacity = read_optional_counter(&device.join("mem_info_vram_total"), &mut partial);
            let used = read_optional_counter(&device.join("mem_info_vram_used"), &mut partial);
            let mut pair = vec![
                observation("capacity", capacity, "adapter_capacity"),
                observation("used", used, "adapter_driver_use"),
                observation("visible_capacity", None, "adapter_capacity"),
                observation("visible_used", None, "adapter_driver_use"),
                observation("gtt_capacity", None, "adapter_capacity"),
                observation("gtt_used", None, "adapter_driver_use"),
            ];
            validate_memory_pairs(&mut pair, &mut partial);
            assert_eq!(pair[1].bytes, None);
            assert!(partial);
            assert!(read_attribute(&device.join("too_long")).is_err());
        }

        #[test]
        fn rejects_device_targets_outside_sys_devices() {
            assert!(is_within_root(
                Path::new("/sys/devices/pci0000:00/0000:00:02.0"),
                Path::new("/sys/devices")
            ));
            assert!(!is_within_root(
                Path::new("/sys/devices-escape/adapter0"),
                Path::new("/sys/devices")
            ));
        }

        #[test]
        fn identifies_card_entries_without_a_fixed_index_ceiling() {
            assert!(is_card_entry(&OsString::from("card15")));
            assert!(is_card_entry(&OsString::from("card4096")));
            assert!(!is_card_entry(&OsString::from("card0-HDMI-A-1")));
            assert!(!is_card_entry(&OsString::from("renderD128")));
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn scans_all_reported_adapters_beyond_old_directory_and_adapter_caps() {
            use std::os::unix::fs::symlink;

            let directory = TestDirectory::new();
            let class_drm = directory.0.join("class-drm");
            let devices = directory.0.join("devices");
            fs::create_dir_all(&class_drm).unwrap();
            fs::create_dir_all(&devices).unwrap();

            // Non-adapter DRM entries must not consume an arbitrary scan budget.
            for index in 0..80 {
                fs::create_dir(class_drm.join(format!("renderD{index}"))).unwrap();
            }
            for index in 0..20 {
                let device = devices.join(format!("gpu-{index}"));
                fs::create_dir(&device).unwrap();
                write(&device, "vendor", "0x1002\n");
                write(&device, "device", "0x1681\n");

                let card = class_drm.join(format!("card{index}"));
                fs::create_dir(&card).unwrap();
                symlink(&device, card.join("device")).unwrap();
            }

            let inventory = collect_from_roots(&class_drm, &devices);
            assert_eq!(inventory.status, InventoryStatus::Complete);
            assert_eq!(inventory.adapters.len(), 20);
            assert!(inventory.adapters.iter().all(|adapter| {
                adapter.vendor_id == Some(0x1002) && adapter.device_id == Some(0x1681)
            }));
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::{sanitize_display_name, Adapter, Inventory, InventoryStatus, MemoryObservation};
    use std::ffi::c_void;
    use std::ptr;

    const SOURCE: &str = "windows_dxgi";
    const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;
    const DXGI_ERROR_NOT_FOUND: i32 = 0x887a0002u32 as i32;
    const FACTORY_ENUM_ADAPTERS1_SLOT: usize = 12;
    const ADAPTER_GET_DESC1_SLOT: usize = 10;
    const UNKNOWN_RELEASE_SLOT: usize = 2;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const IID_IDXGIFACTORY1: Guid = Guid {
        data1: 0x770a_ae78,
        data2: 0xf26f,
        data3: 0x4dba,
        data4: [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
    };

    #[repr(C)]
    struct Luid {
        low_part: u32,
        high_part: i32,
    }

    #[repr(C)]
    struct DxgiAdapterDesc1 {
        description: [u16; 128],
        vendor_id: u32,
        device_id: u32,
        subsystem_id: u32,
        revision: u32,
        dedicated_video_memory: usize,
        dedicated_system_memory: usize,
        shared_system_memory: usize,
        adapter_luid: Luid,
        flags: u32,
    }

    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type EnumAdapters1Fn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
    type GetDesc1Fn = unsafe extern "system" fn(*mut c_void, *mut DxgiAdapterDesc1) -> i32;

    #[link(name = "dxgi")]
    extern "system" {
        fn CreateDXGIFactory1(iid: *const Guid, factory: *mut *mut c_void) -> i32;
    }

    struct ComPtr(*mut c_void);

    impl Drop for ComPtr {
        fn drop(&mut self) {
            let Some(method) = vtable_method(self.0, UNKNOWN_RELEASE_SLOT) else {
                return;
            };
            // SAFETY: the object's IUnknown vtable slot 2 is Release, with this ABI.
            let release: ReleaseFn = unsafe { std::mem::transmute(method) };
            // SAFETY: this pointer came from a successful COM factory or enumeration call.
            unsafe { release(self.0) };
        }
    }

    fn vtable_method(object: *mut c_void, slot: usize) -> Option<*const c_void> {
        if object.is_null() {
            return None;
        }
        // SAFETY: COM interface pointers begin with a pointer to a method table.
        let table = unsafe { *object.cast::<*const *const c_void>() };
        if table.is_null() {
            return None;
        }
        // SAFETY: callers pass only slots defined by the corresponding DXGI interface.
        let method = unsafe { *table.add(slot) };
        (!method.is_null()).then_some(method)
    }

    pub fn capture() -> Inventory {
        let mut factory_pointer = ptr::null_mut();
        // SAFETY: the IID and output pointer have the ABI required by CreateDXGIFactory1.
        let result = unsafe { CreateDXGIFactory1(&IID_IDXGIFACTORY1, &mut factory_pointer) };
        if result < 0 || factory_pointer.is_null() {
            return Inventory::unavailable(SOURCE);
        }
        let factory = ComPtr(factory_pointer);
        let Some(method) = vtable_method(factory.0, FACTORY_ENUM_ADAPTERS1_SLOT) else {
            return Inventory::unavailable(SOURCE);
        };
        // SAFETY: IDXGIFactory1::EnumAdapters1 is vtable slot 12 with this signature.
        let enumerate: EnumAdapters1Fn = unsafe { std::mem::transmute(method) };
        let mut inventory = Inventory {
            status: InventoryStatus::Complete,
            source: SOURCE,
            adapters: Vec::new(),
        };

        let mut index = 0u32;
        loop {
            let mut adapter_pointer = ptr::null_mut();
            // SAFETY: factory is a live IDXGIFactory1 and the output slot is writable.
            let result = unsafe { enumerate(factory.0, index, &mut adapter_pointer) };
            if result == DXGI_ERROR_NOT_FOUND {
                break;
            }
            if result < 0 || adapter_pointer.is_null() {
                if !adapter_pointer.is_null() {
                    drop(ComPtr(adapter_pointer));
                }
                inventory.status = if index == 0 {
                    InventoryStatus::Unavailable
                } else {
                    InventoryStatus::Partial
                };
                break;
            }
            let adapter = ComPtr(adapter_pointer);
            let Some(method) = vtable_method(adapter.0, ADAPTER_GET_DESC1_SLOT) else {
                inventory.status = InventoryStatus::Partial;
                break;
            };
            // SAFETY: IDXGIAdapter1::GetDesc1 is vtable slot 10 with this signature.
            let get_desc: GetDesc1Fn = unsafe { std::mem::transmute(method) };
            // SAFETY: the descriptor is a writable C-layout buffer matching dxgi.h.
            let mut description: DxgiAdapterDesc1 = unsafe { std::mem::zeroed() };
            // SAFETY: adapter is a live IDXGIAdapter1 and description is correctly sized.
            if unsafe { get_desc(adapter.0, &mut description) } < 0 {
                inventory.status = InventoryStatus::Partial;
            } else if let Some(adapter) = adapter_from_desc(&description) {
                if inventory.adapters.try_reserve(1).is_err() {
                    inventory.status = InventoryStatus::Partial;
                    break;
                }
                inventory.adapters.push(adapter);
            }
            // DXGI uses a u32 index. Stop at its numeric boundary, not an
            // arbitrary product limit, and disclose an incomplete inventory.
            let Some(next_index) = index.checked_add(1) else {
                inventory.status = InventoryStatus::Partial;
                break;
            };
            index = next_index;
        }
        inventory
    }

    fn adapter_from_desc(description: &DxgiAdapterDesc1) -> Option<Adapter> {
        if description.flags & DXGI_ADAPTER_FLAG_SOFTWARE != 0 {
            return None;
        }
        let name_end = description
            .description
            .iter()
            .position(|character| *character == 0)
            .unwrap_or(description.description.len());
        let name = String::from_utf16_lossy(&description.description[..name_end]);
        Some(Adapter {
            vendor_id: (description.vendor_id != 0).then_some(description.vendor_id),
            device_id: (description.device_id != 0).then_some(description.device_id),
            name: sanitize_display_name(&name),
            memory_observations: vec![
                MemoryObservation {
                    kind: "dedicated_video_capacity",
                    bytes: u64::try_from(description.dedicated_video_memory).ok(),
                    source: SOURCE,
                    scope: "adapter_capacity",
                },
                MemoryObservation {
                    kind: "dedicated_system_capacity",
                    bytes: u64::try_from(description.dedicated_system_memory).ok(),
                    source: SOURCE,
                    scope: "adapter_capacity",
                },
                MemoryObservation {
                    kind: "shared_system_maximum",
                    bytes: u64::try_from(description.shared_system_memory).ok(),
                    source: SOURCE,
                    scope: "adapter_capacity",
                },
            ],
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn dxgi_layout_matches_windows_sdk_size_t_and_luid_fields() {
            let expected = if cfg!(target_pointer_width = "64") {
                312
            } else {
                296
            };
            assert_eq!(std::mem::size_of::<DxgiAdapterDesc1>(), expected);
        }

        #[test]
        fn converts_dxgi_memory_as_capacity_and_omits_software_adapters() {
            let mut description: DxgiAdapterDesc1 = unsafe { std::mem::zeroed() };
            let name: Vec<u16> = "Integrated GPU\u{1b}[31m".encode_utf16().collect();
            description.description[..name.len()].copy_from_slice(&name);
            description.vendor_id = 0x1002;
            description.device_id = 0x1681;
            description.dedicated_video_memory = 0;
            description.dedicated_system_memory = 64 * 1024 * 1024;
            description.shared_system_memory = 3 * 1024 * 1024 * 1024usize;

            let adapter = adapter_from_desc(&description).unwrap();
            assert_eq!(adapter.name.as_deref(), Some("Integrated GPU[31m"));
            assert_eq!(adapter.vendor_id, Some(0x1002));
            assert_eq!(adapter.memory_observations[0].bytes, Some(0));
            assert_eq!(
                adapter.memory_observations[2].bytes,
                Some(3 * 1024 * 1024 * 1024)
            );
            assert_eq!(adapter.memory_observations[2].scope, "adapter_capacity");

            description.flags = DXGI_ADAPTER_FLAG_SOFTWARE;
            assert!(adapter_from_desc(&description).is_none());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names_drop_controls_and_stop_at_128_characters() {
        let name = format!("GPU\u{1b}[31m{}", "x".repeat(200));
        let sanitized = sanitize_display_name(&name).unwrap();
        assert_eq!(sanitized.chars().count(), 128);
        assert!(!sanitized.chars().any(char::is_control));
        assert_eq!(&sanitized[..3], "GPU");
    }

    #[test]
    fn unavailable_inventory_serializes_explicit_unknown_without_identifiers() {
        let inventory = Inventory::unavailable("test_source");
        let value = inventory.to_json();
        assert_eq!(value["status"], "unavailable");
        assert_eq!(value["source"], "test_source");
        assert!(value["adapters"].as_array().unwrap().is_empty());
        assert!(value.get("adapter_luid").is_none());
        assert!(value.get("pnp_instance_path").is_none());
    }
}
