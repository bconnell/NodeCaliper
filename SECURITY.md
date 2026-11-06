# Security and privacy

NodeCaliper's hardware and model-inspection commands are local and read-only. They do not collect telemetry or contact a remote service. The opt-in benchmark command is different: after the user names a local runtime and GGUF model, it launches that executable with fixed arguments. It does not require elevated privileges.

Hardware inspection uses bounded native GPU inventory. Windows queries DXGI adapter descriptions; Linux resolves DRM device links only under `/sys/devices` and reads fixed sysfs attributes with a 256-byte cap. Enumeration is limited to 16 adapters. Driver names and numeric fields are untrusted; malformed, oversized or inconsistent values are left unknown and may mark the inventory partial. Sanitized adapter names and vendor/device IDs appear in requested local output and can identify the hardware. LUIDs, PnP instance paths and serial numbers are not reported. These fields are not sent anywhere.

With explicit user selection, model-header reads the first 24 bytes of a regular file for header identification. The separate model-summary command traverses up to 1 MiB of the GGUF metadata prefix, scanning up to 128 entries, with checked offsets and bounded string allocation. It reports only selected whitelisted identifiers and numeric fields. The model-validate command checks GGUF metadata encoding and tensor-table structure with limits of 64 MiB traversal, 65,536 entries and tensors, 4 MiB total metadata-key bytes, 4 MiB total tensor-name bytes, and 1,000,000 items per array. It checks supported tensor layouts, dimensions, aligned offsets, non-overlapping extents, UTF-8 metadata string values using a fixed-size buffer, and file bounds. It does not read tensor payloads, validate weight integrity or every metadata value's meaning, establish authenticity or runtime compatibility, or prove that a model fits. It streams metadata string bytes to validate UTF-8 but does not retain or interpret their contents. Reports omit paths, metadata values, and tensor names. Links, devices and special files are rejected before normal file opening; file contents are not guaranteed to remain unchanged during inspection.

The GGUF readers validate the type of the opened file handle before parsing. On Unix, they open with nonblocking and no-follow flags, so a path changed to a FIFO cannot stall the open and a final-component symlink is not followed. On Windows, they open the final reparse point itself and reject a handle marked as a reparse point before parsing. These controls apply to the final path component; parent-directory redirection and replacement by another regular file are not prevented. On every platform, this is not an immutable-file guarantee: a replacement regular file may be opened, and file contents can change during inspection.

This is not a blanket guarantee about the host OS, dependencies, files on remote mounts, or inference tools a user may operate separately. The current executable does not implement a third-party privacy audit.

## Benchmark runtime boundary

The benchmark preflight checks the selected model's file metadata and header, then passes its path to the external runtime, which opens it later. NodeCaliper does not pin the model file between preflight and launch; a process able to replace the path after the check can change the bytes the runtime loads, including the file size. The preflight estimate describes only the checked metadata and cannot prevent this race.

The selected runtime is third-party code. NodeCaliper resolves its path to an absolute path before checking and launching it, so command-name search cannot substitute a different executable after preflight. Windows runtime paths must identify an `.exe` file. The path is still subject to filesystem changes after inspection; this is not an immutable file-handle guarantee. The runtime inherits NodeCaliper's process identity and permissions, environment apart from `HF_TOKEN`, `HF_HUB_TOKEN` and `HUGGING_FACE_HUB_TOKEN`, and access to local files and network resources. On Linux, the benchmark child sets `PR_SET_NO_NEW_PRIVS` before exec; the runtime does not start if the kernel cannot set this flag. This prevents set-user-ID/set-group-ID bits and file capabilities from granting additional privileges through exec. It does not remove privileges already held by NodeCaliper. NodeCaliper does not sandbox the runtime, audit its license or dependencies, restrict its network access, or prove it operates offline. Use only an executable you trust.

The benchmark uses fixed arguments, closes stdin, bounds stdout and stderr to 1 MiB each, rejects oversized output, and terminates the owned process group or Windows Job Object on timeout, cancellation or capture failure. After requesting termination it polls for up to one second for the direct child to exit; the pipe readers share a separate one-second drain deadline. Cleanup failures return fixed errors. On Unix, a deliberately detached descendant can escape the owned process group, keep a pipe open, or continue running; NodeCaliper cannot guarantee cleanup of that process. The process group and Job Object are for bounded cancellation and cleanup, not a security sandbox. The report omits selected paths and arbitrary runtime strings. A successful report records the runtime build identifiers and requested controls, but does not certify general model compatibility, GPU use, privacy, or calibration accuracy. The memory estimate is model file size + 512 MiB overhead + 1024 MiB reserve; runtime allocations, other processes, and GPU allocations may exceed it. Reported working set is a process memory observation and may omit device memory.

## Trust boundaries

* Model-file paths are explicitly supplied by the user. Paths must not be included in JSON, error messages, or diagnostic output.
* File-size estimates are not proof that model files are well formed or executable.
* The GGUF header probe limits reads to 24 bytes and recognizes version and declared counts only. It never treats these claims as verified complete model contents.
* The optional summary probe reports whether the metadata scan completed. A complete metadata scan does not validate tensor integrity, model authenticity, model licenses, runtime behavior or private-network exposure. Files can change between metadata checks and reads; this is not an adversarially race-free operating-system file handle security guarantee.
* The model-validate command checks bounded GGUF structure only. It does not read or validate tensor payloads, verify weights, prove metadata semantics, authenticity, model fit, or compatibility with an inference runtime. Its successful result must not be presented as proof of those properties.
* The code does not monitor sockets or diagnose censorship, malicious runtimes, operating-system compromise, or data exfiltration.
* Numeric CLI inputs are bounded or checked before arithmetic.
* The CPU probe has a fixed upper iteration bound. It launches no children and performs no inference.
* Memory information is unavailable when the supported platform API cannot provide it.
* Build and test tooling must not mutate unrelated workspaces or use privileged system changes.

## Vulnerability reports

Please use a private GitHub security advisory for this repository when available. Do not publish exploit details or personal system data in public issues. An issue is appropriate for non-sensitive correctness defects.

Security claims and supported platform statements must be updated only after actual implementation and verification.
