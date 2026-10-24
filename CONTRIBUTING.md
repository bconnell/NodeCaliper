# Contributing to NodeCaliper

Contributions are welcome for measurable improvements to local capability assessment, safety, and portability. Proposed behavior should have a clear user-visible outcome and reproducible evidence.

Before a pull request, run the local gate in scripts/check.sh or scripts/check.ps1. It checks formatting, lint warnings, tests, a release build, JSON reporting, and rejection of excessive probe work. Include observed commands and results rather than asserting that checks passed without running them.

Please keep changes small and coherent, avoid introducing unnecessary dependencies, and provide test coverage for failures and resource boundaries. Do not add telemetry, implicit downloads, global system configuration changes, unrestricted child-process execution, or sensitive data to reports.

The software is licensed under MPL 2.0. New or modified source files should carry an SPDX-License-Identifier: MPL-2.0 comment. Contributions must be your own or properly authorized; preserve required upstream notices and credit.

See docs/ARCHITECTURE.md and docs/VALIDATION.md for technical expectations.
