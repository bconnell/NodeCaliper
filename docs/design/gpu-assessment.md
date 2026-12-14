# GPU and Shared-Memory Assessment Design

**Status: implemented in the current candidate.** This records the selected design and its remaining validation gaps; it is not a release-support claim.

## Goal

Add a bounded, read-only inventory of graphics adapters and source-qualified memory observations to NodeCaliper. Make shared-memory constraints visible on modest and integrated systems while keeping inference compatibility and GPU allocation explicitly unverified.

## Current state

`hardware::Snapshot` reports OS, architecture, logical processors, physical memory and a resource-aware GPU inventory. The benchmark captures that inventory before launch. An opt-in GPU-layer count and adapter inventory still do not confirm adapter selection, offload, runtime GPU allocation, model fit or runtime compatibility.

## Selected approach

Use native platform interfaces and return unknown values when a platform or driver does not expose a field. This follows the current request for hardware assessment while avoiding optional utilities and preserving the CLI's local, dependency-light behavior.

### Approaches considered

| Approach | Trade-off | Disposition |
| --- | --- | --- |
| Native Windows DXGI plus read-only Linux DRM sysfs | Bounded and local, but Linux memory fields vary by driver and unavailable values stay unknown. | Selected and implemented in this candidate. |
| Invoke optional tools such as `vulkaninfo` or `lspci` | Broader device detail on some hosts, but adds tool/version parsing and an external-process dependency to inspection. | Not selected. |
| Report only device identity | Simplest and least likely to overstate memory, but does not expose the shared-memory constraints the roadmap calls for. | Not selected. |

### Windows

Enumerate hardware adapters through DXGI and report bounded adapter description, vendor/device IDs, and the `DXGI_ADAPTER_DESC1` dedicated-video, dedicated-system, and shared-system memory fields. Exclude software adapters from hardware capability rows. Do not call `IDXGIAdapter3::QueryVideoMemoryInfo` for benchmark fit: its current budget and usage belong to the calling NodeCaliper process, not the separately launched inference runtime. Do not label `SharedSystemMemory` as free or currently available memory; Windows documents it as the maximum system memory the adapter may consume.

### Linux

Read the bounded DRM sysfs inventory under `/sys/class/drm`. Report vendor/device IDs and an optional bounded model name when exposed. For AMDGPU only, read `mem_info_vram_total`, `mem_info_vram_used`, visible-VRAM counters and GTT counters when present. Other drivers and absent fields remain unknown. Do not invoke `lspci`, `vulkaninfo`, or another external program from the product.

The kernel documents AMDGPU's VRAM and GTT counters as driver sysfs observations; their presence is driver-specific. They describe adapter-level capacity or use, not memory attributable to a NodeCaliper-launched inference process.

## Report contract

- Add an optional `gpu_inventory` object to `inspect --json` and benchmark output. For a benchmark, capture this context with the host snapshot before the selected child launches and include it in that run's report; it is not a measurement of runtime GPU activity.
- The object records an inventory status (`complete`, `partial`, or `unavailable`), the platform source, and zero or more adapters. `complete` means enumeration ended normally, including a valid empty result; `partial` means a cap or source failure interrupted enumeration after it began; `unavailable` means no supported source could establish an inventory. Source-specific fields may still be unknown.
- Each adapter records vendor/device IDs, a sanitized display name capped at 128 characters when available, and source-qualified memory observations. Each observation distinguishes capacity from current driver-reported use and identifies its scope.
- Do not include adapter LUIDs, PnP instance paths, serials, subsystem identifiers, arbitrary driver text, or user-selected paths. Keep display names length-limited and remove control characters.
- Represent unsupported, inaccessible, malformed, or unavailable values as unknown; never substitute zero.
- Do not infer `integrated` or `discrete` from vendor IDs or memory sizes. If the OS source exposes shared and dedicated segments, report those facts directly and leave device class unknown unless an explicit trustworthy classification is available.
- Keep the JSON schema at version 1 because this is an optional additive object; document that older consumers can ignore it.
- Keep inference fit status unverified. A hardware capacity or driver-wide usage observation does not establish whether the selected runtime can use the adapter or how much memory its model will allocate.

## Bounds and security

- Enumerate OS-reported adapters until the OS reports completion or available allocation capacity is exhausted, without a fixed adapter count. Linux filters non-card entries before allocation. Read at most 256 bytes per sysfs attribute. On allocation failure or a source error, return `partial` with the facts collected so far.
- Resolve Linux adapter links only to their expected `/sys/devices` targets; reject unexpected targets and return unknown rather than traversing outside that subtree.
- Perform no network requests, downloads, privilege elevation, device configuration, or system-setting changes.
- Treat every driver string and numeric field as untrusted; parse checked unsigned byte counts, reject overflow and inconsistent values, and emit fixed diagnostics.
- Keep the selected runtime outside the trust boundary. Requested GPU layers and adapter observations remain separate from measured inference results.

## Validation status

- Tests cover DXGI field conversion and structure layout, software-adapter exclusion, Linux fixture parsing, numeric and byte bounds, adapter-count bounds, path containment, inconsistent counters, name sanitization, JSON privacy exclusions and explicit false fit/allocation claims.
- The native Windows release executable returned one DXGI adapter on the current host, matching the independent Windows video-controller name and PCI IDs. DXGI and WMI memory values are separate source observations and were not treated as equal.
- Native Linux compilation and an independent DRM/AMDGPU comparison have not been run. Windows parser fixtures do not satisfy that gate.
- Rust CLI integration tests check the versioned inventory schema, caps, privacy exclusions, and explicit false fit/allocation claims. The release executable smoke separately exercised inspect, evaluate and CPU-probe JSON plus path-redacting negative controls. A real inference runtime/model pair has not been run.
- The complete `scripts/check.ps1` wrapper was not run because its 1 GiB free-physical-memory preflight remained unsatisfied; PowerShell 5.1 syntax parsing passed and direct bounded Cargo gates were run separately.
- Real-runtime GPU allocation, model compatibility, fit prediction, held-out calibration, broader low-end systems, and integrated/discrete performance remain separate acceptance requirements.

## Documentation changes

Update README, architecture, roadmap, validation and release-acceptance documentation with the field meanings, sources, unknown behavior, platform coverage and explicit inference-fit limitation. Update SECURITY.md only if the implementation changes a security boundary or report privacy behavior.

## Primary platform references

- [Microsoft: DXGI_ADAPTER_DESC1](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/ns-dxgi-dxgi_adapter_desc1) defines dedicated video, dedicated system and shared system memory values; shared system memory is a maximum, not a free-memory reading.
- [Microsoft: IDXGIAdapter3::QueryVideoMemoryInfo](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/nf-dxgi1_4-idxgiadapter3-queryvideomemoryinfo) and [DXGI_QUERY_VIDEO_MEMORY_INFO](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/ns-dxgi1_4-dxgi_query_video_memory_info) describe a process's current budget and usage.
- [Linux kernel: AMDGPU driver memory information](https://docs.kernel.org/gpu/amdgpu/driver-misc.html) documents VRAM and GTT sysfs counters and their driver-specific availability.
