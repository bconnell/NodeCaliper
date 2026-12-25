# Dependency license source audit

Audit date: 2026-10-26. Scope: the 23 registry packages in `Cargo.lock`, vendored with `cargo vendor --locked` under the ignored repository `target` directory. The table records the `license` field from each vendored package's `Cargo.toml` and whether its published source archive contains a license-related file. It does not interpret license compatibility or establish legal clearance.

| Package | Version | Declared license field | License-related file in source archive |
| --- | --- | --- | --- |
| `bitflags` | 2.13.2 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `block2` | 0.6.2 | `MIT` | None found |
| `cfg_aliases` | 0.2.2 | `MIT` | `LICENSE`, `NOTICES.md` |
| `cfg-if` | 1.0.5 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `ctrlc` | 3.5.2 | `MIT/Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `dispatch2` | 0.3.1 | `Zlib OR Apache-2.0 OR MIT` | None found |
| `itoa` | 1.0.18 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `libc` | 0.2.191 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `memchr` | 2.8.3 | `Unlicense OR MIT` | `COPYING`, `LICENSE-MIT` |
| `nix` | 0.31.3 | `MIT` | `LICENSE` |
| `objc2` | 0.6.5 | `MIT` | None found |
| `objc2-encode` | 4.1.0 | `MIT` | None found |
| `proc-macro2` | 1.0.107 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `quote` | 1.0.47 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `serde` | 1.0.229 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `serde_core` | 1.0.229 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `serde_derive` | 1.0.229 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `serde_json` | 1.0.154 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `syn` | 3.0.9 | `MIT OR Apache-2.0` | `LICENSE-APACHE`, `LICENSE-MIT` |
| `unicode-ident` | 1.0.27 | `(MIT OR Apache-2.0) AND Unicode-3.0` | `LICENSE-APACHE`, `LICENSE-MIT`, `LICENSE-UNICODE` |
| `windows-link` | 0.2.1 | `MIT OR Apache-2.0` | `license-apache-2.0`, `license-mit` |
| `windows-sys` | 0.61.2 | `MIT OR Apache-2.0` | `license-apache-2.0`, `license-mit` |
| `zmij` | 1.0.23 | `MIT` | `LICENSE-MIT` |

## Missing source archive files

`block2`, `dispatch2`, `objc2` and `objc2-encode` declare license identifiers in package metadata but contain no `LICENSE`, `LICENCE`, `COPYING` or `NOTICE` file in the vendored crate source. Their package metadata has no `license-file` field either.

The vendored `.cargo_vcs_info.json` files identify these exact upstream source revisions in `madsmtm/objc2`:

| Package | Upstream revision | Upstream license description |
| --- | --- | --- |
| `block2` | `b4167b582b2f75f9a1be75495c41b765344fd03c` | [LICENSE.md](https://github.com/madsmtm/objc2/blob/b4167b582b2f75f9a1be75495c41b765344fd03c/LICENSE.md) |
| `dispatch2` | `8852b424193ca41602281b3d7540d7c8ed51e49a` | [LICENSE.md](https://github.com/madsmtm/objc2/blob/8852b424193ca41602281b3d7540d7c8ed51e49a/LICENSE.md) |
| `objc2` | `d7d2fa23ceaa5e6096c923b081040e5d81b3b9df` | [LICENSE.md](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md) |
| `objc2-encode` | `8d214f5477365ffcbcbb7de058c86ed9a518efb7` | [LICENSE.md](https://github.com/madsmtm/objc2/blob/8d214f5477365ffcbcbb7de058c86ed9a518efb7/LICENSE.md) |

Those upstream files have the same Git blob (`540ae4c81adb5f64a9f61e222b688880da24300e`). They describe `objc2`, `block2`, `objc2-foundation` and `objc2-encode` as MIT licensed, and other crates in that repository as Zlib, Apache-2.0 or MIT licensed. They also state that these crates are usually derived from Apple SDKs and raise uncertainty about distribution under the Xcode license. This audit records that upstream statement without reaching a legal conclusion.

## Release status

A repository notice bundle is now indexed in [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md), with source files under [third-party-licenses](../third-party-licenses/). It covers the 23 registry packages in Cargo.lock, including target-specific and development dependencies, and copies source-archive license and notice files verbatim. For the four archives without license files, the bundle contains LICENSE.md from the exact upstream revisions listed above; all four files have Git blob 540ae4c81adb5f64a9f61e222b688880da24300e. This source-level bundle does not determine license compatibility or provide legal clearance. The upstream Apple SDK distribution uncertainty remains unresolved and must be resolved for shipped targets before binary distribution; the bundle scope must also be checked against each target-specific distribution.

## Advisory snapshot - 2026-10-26

On exact local candidate `bc7fb14fc49dafca4ea69029e924e1632a8274eb`, GitHub's public global security-advisory API was queried with `ecosystem=rust` and an `affects` filter containing each exact `package@version` in the table above. Separate requests selected `reviewed`, `unreviewed` and `malware`; each returned zero matching advisories. GitHub documents that `affects` accepts package names with optional versions and that the type filter selects these advisory classes ([API reference](https://docs.github.com/en/enterprise-cloud@latest/rest/security-advisories/global-advisories)).

This is a dated query of the locked versions, not continuous monitoring or a `cargo-audit`/`cargo-deny` execution. The declared license fields and bundled files do not establish compatibility or legal clearance; the Apple SDK/Xcode distribution question above remains open.

## RustSec advisory database cross-check — 2026-10-26

On current local candidate `0fd36b6df4378c0af9bc8a8a546e874c0e852cc5`, the `Cargo.lock` blob is `5842a89d369c6c5a2da158b6ff3d9ca72fb81c76`, matching the lockfile used by the version-filtered GitHub advisory query above. I enumerated all 967 crate directories in the [RustSec advisory database at commit `21d909e4c8bd4e14c7aea58bf980c881a0053ab1`](https://github.com/RustSec/advisory-db/commit/21d909e4c8bd4e14c7aea58bf980c881a0053ab1). Of the 23 locked package names, only `nix` had an advisory directory. Its [RUSTSEC-2021-0119 record](https://github.com/RustSec/advisory-db/blob/21d909e4c8bd4e14c7aea58bf980c881a0053ab1/crates/nix/RUSTSEC-2021-0119.md) describes an out-of-bounds write in `nix::unistd::getgrouplist` and lists `>= 0.23.0` as patched; the locked `nix` version is `0.31.3`. The other 22 locked names had no advisory entries in that database snapshot.

This is a source-database cross-check for the exact lockfile, not a `cargo-audit` run, a live monitor, or an assessment of advisories added after that database commit. `cargo-audit` and `cargo-deny` are not installed in this environment. It does not establish license compatibility or legal clearance.

## GitHub exact-lock advisory query — 2026-11-06

The current `Cargo.lock` blob remains `5842a89d369c6c5a2da158b6ff3d9ca72fb81c76`, identical to the lockfile audited above. On 2026-11-06, an unauthenticated read queried GitHub's public [global security advisory endpoint](https://docs.github.com/en/rest/security-advisories/global-advisories#list-global-security-advisories) for the 23 exact `package@version` pairs in the table. The endpoint's `ecosystem=rust` and `affects` filters were used in three requests selecting `reviewed`, `unreviewed`, and `malware`; each returned zero matching advisories.

This is a date-bound lookup of those exact locked versions, not a `cargo-audit` or `cargo-deny` run, continuous monitoring, a review of transitive packages outside the lock, or legal clearance. The source/license-file inventory above is still dated 2026-10-26. License compatibility and the Apple SDK/Xcode distribution question remain unresolved.

## Current advisory, license metadata and target graph check — 2026-11-07

On exact main candidate `8271372b5875947a264ce8e55ab5788fb0153ded`, the `Cargo.lock` Git blob remains `5842a89d369c6c5a2da158b6ff3d9ca72fb81c76`. A read-only [OSV batch query](https://google.github.io/osv.dev/post-v1-querybatch/) queried all 23 exact registry package names and versions using the `crates.io` ecosystem. The response contained 23 result items, no vulnerability records and no pagination tokens. This is a dated lookup in OSV's available advisory data; it does not establish that no unreported advisory exists, replace a dedicated scanner, or provide continuous monitoring.

The crates.io [version endpoint](https://crates.io/api/v1/crates/ctrlc/3.5.2) returned a nonempty declared `license` field for all 23 exact locked versions. These are package-published metadata values, not a legal compatibility or clearance determination. The source archive and notice-file inventory above remains the separate 2026-10-26 audit.

The current crates.io dependency metadata for [`ctrlc` 3.5.2](https://crates.io/api/v1/crates/ctrlc/3.5.2/dependencies) declares `dispatch2` only for `cfg(target_vendor = "apple")`, `nix` for `cfg(unix)`, and `windows-sys` for `cfg(windows)`. This target metadata indicates that the `dispatch2`/`objc2` chain is not selected by NodeCaliper's documented Windows x86_64 or Linux x86_64 build targets. This is a target-graph inference from registry metadata, not a compiled-artifact SBOM or legal opinion. The Apple SDK/Xcode distribution concern remains open for any Apple-targeted build or distribution of Apple-derived code. NodeCaliper does not currently claim Apple support; legal/license clearance and distribution-specific review remain open.

## Notice bundle file-reference check — 2026-11-07

On `main` candidate `4a87079e2103aa77be1a1fcefa2c62d05d4de8bf`, `Cargo.lock` blob `5842a89d369c6c5a2da158b6ff3d9ca72fb81c76` contained 24 package records: the NodeCaliper package and 23 registry dependencies. `THIRD-PARTY-NOTICES.md` contained 41 unique local links under `third-party-licenses/`; all 41 resolved to tracked files, with no missing reference or unreferenced tracked license file. This was a read-only text and path check. It does not establish target-specific binary contents, license compatibility, legal clearance or distribution approval.


## Locked dependency security refresh — 2026-12-25

A read-only OSV batch query on all 23 exact registry package versions
identified RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659 in
the previous `serde_json 1.0.154` lock. The parser used JSON from a
user-selected runtime, so the affected untrusted-input boundary was
prioritized. The corrected lock selects `serde_json 1.0.157`, the minimum
version fixed for all three advisories. A second exact-version OSV query
returned 23 results, zero vulnerability records and zero pagination tokens.
This is a dated advisory lookup, not a guarantee against future or undisclosed
issues. Direct `serde` usage for rejecting duplicate measurement fields
reuses the same dependency family; no new registry package is added. The package gate also reported that the previously locked serde, serde_core and serde_derive 1.0.229 releases had been yanked. The candidate updates these three together to non-yanked 1.0.230; the crate license files were compared byte-for-byte with the prior bundled texts.
The Apache and MIT license texts in the verified 1.0.157 crate archive are
byte-identical to the previous bundled texts; the notice links now identify
the current version. Legal and distribution-specific review remains open.
