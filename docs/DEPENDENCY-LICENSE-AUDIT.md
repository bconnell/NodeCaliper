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

This inventory is not a third-party notice bundle and does not establish license clearance. Before distributing binaries, resolve the upstream Apple SDK licensing question for any shipped target that includes these crates, verify the applicable license texts and attribution requirements, and package notices for the actual target-specific dependency set. The source crate archive and current release evidence do not satisfy those steps.
