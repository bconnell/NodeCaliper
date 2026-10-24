# Security and privacy

NodeCaliper's current executable is a local, read-only assessment tool. It must not collect telemetry or contact a remote service, spawn inference software, or require elevated privileges. Hardware inspection reads platform-owned operating-system interfaces. The optional model-file mode reads file metadata, not file contents.

With explicit user selection, model-header can read the first 24 bytes of a regular file for header identification. This does not parse complete model metadata, inspect model weights, or validate inference safety. Links, devices and special files are rejected before normal file opening.

This is not a blanket guarantee about the host OS, dependencies, files on remote mounts, or inference tools a user may operate separately. The current executable does not implement a third-party privacy audit.

## Trust boundaries

* Model-file paths are explicitly supplied by the user. Paths must not be included in JSON, error messages, or diagnostic output.
* File-size estimates are not proof that model files are well formed or executable.
* The GGUF header probe limits reads to 24 bytes and recognizes version and declared counts only. It never treats these claims as verified complete model contents.
* The code does not monitor sockets or diagnose censorship, malicious runtimes, operating-system compromise, or data exfiltration.
* Numeric CLI inputs are bounded or checked before arithmetic.
* The CPU probe has a fixed upper iteration bound. It launches no children and performs no inference.
* Memory information is unavailable when the supported platform API cannot provide it.
* Build and test tooling must not mutate unrelated workspaces or use privileged system changes.

## Vulnerability reports

Please use a private GitHub security advisory for this repository when available. Do not publish exploit details or personal system data in public issues. An issue is appropriate for non-sensitive correctness defects.

Security claims and supported platform statements must be updated only after actual implementation and verification.
