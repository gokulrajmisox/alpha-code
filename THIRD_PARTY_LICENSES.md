# Third-Party Licenses

This document records third-party dependencies resolved in this repository snapshot,
generated directly from `Cargo.lock`, the local Cargo registry cache,
`sdk/typescript/package-lock.json`, `telemetry-worker/package.json`, and `vendor/`.

> **Audit completeness notice:** Out of **946** external Cargo packages in `Cargo.lock`,
> **649** were present in the local offline Cargo cache and inspected from their crate
> `Cargo.toml` manifests. The remaining **297** packages (predominantly platform-specific,
> optional, or dev dependencies not downloaded on this Windows host) are listed below and
> **must be audited** with `cargo-deny` or `cargo-license` in a connected Linux/macOS/Windows
> CI environment before public binary redistribution.

## 1. Vendored Third-Party & Forked Crates (`vendor/`)

| Component | Version | Declared License | Upstream / Attribution | License File Present? |
| --- | --- | --- | --- | --- |
| `vendor/mermaid-rs-renderer` | `0.3.1` | `MIT` | `https://github.com/1jehuang/mermaid-rs-renderer` — Copyright (c) 2026 mermaid-rs-renderer contributors | Yes (`vendor/mermaid-rs-renderer/LICENSE`) |
| `vendor/ratatui-alpha` (`ratatui-core`, `ratatui-widgets`) | `0.1.0` / `0.3.0` | `MIT` | `https://github.com/ratatui/ratatui` — Florian Dehau `<work@fdehau.com>`, The Ratatui Developers | **No** — missing; restore verbatim before redistribution |
| `vendor/agentgrep` | `0.2.0` | `MIT` | Upstream copyright notice not listed in vendored directory | **No** — missing; verify and restore before redistribution |

## 2. Existing Independently Declared MIT Components

| Component | Declared License | Notes |
| --- | --- | --- |
| `crates/alpha-vision` | `MIT` | Clean-room design referencing `lymvista/DeskDive` v0.3.0 (`MIT OR Apache-2.0`) per `docs/ALPHA_VISION_ARCHITECTURE_AND_LICENSING.md` |
| `crates/alpha-gpui-components` | `MIT` | Standalone crate (`[workspace]` excluded from root workspace) |
| `sdk/typescript` (`@alpha-code/sdk`) | `MIT` | Manifest declares `"author": "Jeremy Huang"` |
| `sdk/npm/*` (`@alpha-code/alpha-code-*`) | `MIT` | Six platform binary wrapper packages |
| `packaging/crates-io-placeholder` | `MIT` | Standalone crate name placeholder (`v0.0.1`) |

## 3. TypeScript SDK npm Dependencies (`sdk/typescript/package-lock.json`)

| Package | Version | License | Scope |
| --- | --- | --- | --- |
| `@alpha-code/alpha-darwin-arm64` | `1.3.0` | `See package manifest (`sdk/npm/*`, MIT)` | optional |
| `@alpha-code/alpha-darwin-x64` | `1.3.0` | `See package manifest (`sdk/npm/*`, MIT)` | optional |
| `@alpha-code/alpha-linux-arm64` | `1.3.0` | `See package manifest (`sdk/npm/*`, MIT)` | optional |
| `@alpha-code/alpha-linux-x64` | `1.3.0` | `See package manifest (`sdk/npm/*`, MIT)` | optional |
| `@alpha-code/alpha-win32-arm64` | `1.3.0` | `See package manifest (`sdk/npm/*`, MIT)` | optional |
| `@alpha-code/alpha-win32-x64` | `1.3.0` | `See package manifest (`sdk/npm/*`, MIT)` | optional |
| `@types/node` | `22.20.1` | `MIT` | dev |
| `ajv` | `8.20.0` | `MIT` | runtime |
| `fast-deep-equal` | `3.1.3` | `MIT` | runtime |
| `fast-uri` | `3.1.8` | `BSD-3-Clause` | runtime |
| `json-schema-traverse` | `1.0.0` | `MIT` | runtime |
| `require-from-string` | `2.0.2` | `MIT` | runtime |
| `typescript` | `5.9.3` | `Apache-2.0` | dev |
| `undici-types` | `6.21.0` | `MIT` | dev |

## 4. Telemetry Worker Dependencies (`telemetry-worker/package.json`)

| Package | Version Spec | License | Scope |
| --- | --- | --- | --- |
| `wrangler` | `^4` | Not locked locally (no lockfile in `telemetry-worker/`) | dev (`private: true`) |

## 5. Rust Registry Dependencies Summary (`Cargo.lock` — 649 Inspected)

| License Expression | Crate Count | Representative Packages |
| --- | --- | --- |
| `MIT OR Apache-2.0` | 296 | `aes@0.8.4`, `ahash@0.8.12`, `allocator-api2@0.2.21`, `anstream@1.0.0`, `anstyle@1.0.13`, … (+291) |
| `MIT` | 151 | `adobe-cmap-parser@0.4.1`, `aliasable@0.1.3`, `async-stream@0.3.6`, `async-stream-impl@0.3.6`, `azure_core@1.0.0`, … (+146) |
| `Apache-2.0 OR MIT` | 39 | `async-lock@3.4.2`, `atomic-waker@1.1.2`, `autocfg@1.5.0`, `bit-set@0.10.0`, `bit-set@0.8.0`, … (+34) |
| `Apache-2.0` | 36 | `aws-config@1.9.0`, `aws-credential-types@1.3.0`, `aws-runtime@1.8.1`, `aws-sdk-bedrock@1.148.0`, `aws-sdk-bedrockruntime@1.136.0`, … (+31) |
| `MIT/Apache-2.0` | 34 | `base64@0.13.1`, `bit-set@0.5.3`, `bit-vec@0.6.3`, `bitflags@1.3.2`, `bufstream@0.1.4`, … (+29) |
| `Unicode-3.0` | 18 | `icu_collections@2.1.1`, `icu_locale_core@2.1.1`, `icu_normalizer@2.1.1`, `icu_normalizer_data@2.1.1`, `icu_properties@2.1.2`, … (+13) |
| `BSD-3-Clause` | 9 | `sha1_smol@1.0.1`, `subtle@2.6.1`, `tiny-skia@0.11.4`, `tiny-skia@0.12.0`, `tiny-skia-path@0.11.4`, … (+4) |
| `Unlicense OR MIT` | 7 | `aho-corasick@1.1.4`, `byteorder@1.5.0`, `byteorder-lite@0.1.0`, `globset@0.4.18`, `ignore@0.4.25`, … (+2) |
| `MIT OR Apache-2.0 OR Zlib` | 6 | `lru-slab@0.1.2`, `tinyvec_macros@0.1.1`, `zune-core@0.4.12`, `zune-core@0.5.1`, `zune-jpeg@0.4.21`, … (+1) |
| `Apache-2.0/MIT` | 5 | `atomic@0.6.1`, `bytecount@0.6.9`, `bytes-utils@0.1.4`, `postscript@0.14.1`, `rayon-cond@0.4.0` |
| `Zlib OR Apache-2.0 OR MIT` | 5 | `bytemuck@1.25.2`, `bytemuck_derive@1.10.2`, `safe_arch@0.9.3`, `tinyvec@1.10.0`, `wide@0.8.3` |
| `Apache-2.0 OR ISC OR MIT` | 3 | `hyper-rustls@0.27.7`, `rustls@0.23.46`, `rustls-native-certs@0.8.3` |
| `MIT / Apache-2.0` | 3 | `cassowary@0.3.0`, `euclid@0.20.14`, `float-ord@0.3.2` |
| `Zlib` | 3 | `foldhash@0.1.5`, `foldhash@0.2.0`, `slotmap@1.1.1` |
| `Apache-2.0 OR MIT OR Zlib` | 2 | `macro_rules_attribute@0.2.2`, `macro_rules_attribute-proc_macro@0.2.2` |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | 2 | `zerocopy@0.8.33`, `zerocopy-derive@0.8.33` |
| `BSD-3-Clause OR Apache-2.0` | 2 | `moxcms@0.7.11`, `pxfm@0.1.27` |
| `BSL-1.0` | 2 | `clipboard-win@5.4.1`, `error-code@3.3.2` |
| `ISC` | 2 | `rustls-webpki@0.103.16`, `untrusted@0.9.0` |
| `MPL-2.0` | 2 | `dyn-eq@0.1.3`, `option-ext@0.2.0` |
| `Unlicense/MIT` | 2 | `same-file@1.0.6`, `walkdir@2.5.0` |
| `(Apache-2.0 OR MIT) AND BSD-3-Clause` | 1 | `encoding_rs@0.8.35` |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | 1 | `unicode-ident@1.0.22` |
| `(MIT OR Apache-2.0) AND Unicode-DFS-2016` | 1 | `finl_unicode@1.4.0` |
| `0BSD` | 1 | `quoted_printable@0.5.1` |
| `0BSD OR MIT OR Apache-2.0` | 1 | `adler2@2.0.1` |
| `Apache-2.0 / MIT` | 1 | `fnv@1.0.7` |
| `Apache-2.0 AND ISC` | 1 | `ring@0.17.14` |
| `Apache-2.0 OR BSL-1.0` | 1 | `ryu@1.0.22` |
| `Apache-2.0 OR GPL-2.0-only` | 1 | `self_cell@1.3.0` |
| `BSD-2-Clause` | 1 | `arrayref@0.3.9` |
| `BlueOak-1.0.0 OR MIT OR Apache-2.0` | 1 | `anymap3@1.0.1` |
| `CC0-1.0 OR MIT-0 OR Apache-2.0` | 1 | `dunce@1.0.5` |
| `CDLA-Permissive-2.0` | 1 | `webpki-roots@1.0.10` |
| `ISC AND (Apache-2.0 OR ISC)` | 1 | `aws-lc-rs@1.18.1` |
| `ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)` | 1 | `aws-lc-sys@0.45.0` |
| `MIT AND Unicode-DFS-2016` | 1 | `wezterm-bidi@0.2.3` |
| `MIT OR Apache-2.0 OR CC0-1.0` | 1 | `fast-srgb8@1.0.0` |
| `MIT OR Zlib OR Apache-2.0` | 1 | `miniz_oxide@0.8.9` |
| `MIT-0` | 1 | `borrow-or-share@0.2.4` |
| `WTFPL` | 1 | `terminfo@0.9.0` |

## 6. Notable Non-MIT/Apache License Expressions (Inspected Crates)

See [docs/LICENSE_COMPATIBILITY.md](docs/LICENSE_COMPATIBILITY.md) for compatibility analysis.

| Crate | Version | License | Category |
| --- | --- | --- | --- |
| `finl_unicode` | `1.4.0` | `(MIT OR Apache-2.0) AND Unicode-DFS-2016` | Unicode data terms |
| `ring` | `0.17.14` | `Apache-2.0 AND ISC` | Permissive |
| `self_cell` | `1.3.0` | `Apache-2.0 OR GPL-2.0-only` | Dual copyleft/permissive (elect Apache-2.0) |
| `clipboard-win` | `5.4.1` | `BSL-1.0` | Permissive |
| `error-code` | `3.3.2` | `BSL-1.0` | Permissive |
| `webpki-roots` | `1.0.10` | `CDLA-Permissive-2.0` | Data / CA certificate license |
| `rustls-webpki` | `0.103.16` | `ISC` | Permissive |
| `untrusted` | `0.9.0` | `ISC` | Permissive |
| `aws-lc-rs` | `1.18.1` | `ISC AND (Apache-2.0 OR ISC)` | Permissive |
| `aws-lc-sys` | `0.45.0` | `ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)` | Permissive |
| `wezterm-bidi` | `0.2.3` | `MIT AND Unicode-DFS-2016` | Unicode data terms |
| `dyn-eq` | `0.1.3` | `MPL-2.0` | Weak copyleft (file-level) |
| `option-ext` | `0.2.0` | `MPL-2.0` | Weak copyleft (file-level) |
| `icu_collections` | `2.1.1` | `Unicode-3.0` | Unicode data terms |
| `icu_locale_core` | `2.1.1` | `Unicode-3.0` | Unicode data terms |
| `icu_normalizer` | `2.1.1` | `Unicode-3.0` | Unicode data terms |
| `icu_normalizer_data` | `2.1.1` | `Unicode-3.0` | Unicode data terms |
| `icu_properties` | `2.1.2` | `Unicode-3.0` | Unicode data terms |
| `icu_properties_data` | `2.1.2` | `Unicode-3.0` | Unicode data terms |
| `icu_provider` | `2.1.1` | `Unicode-3.0` | Unicode data terms |
| `litemap` | `0.8.1` | `Unicode-3.0` | Unicode data terms |
| `potential_utf` | `0.1.4` | `Unicode-3.0` | Unicode data terms |
| `tinystr` | `0.8.2` | `Unicode-3.0` | Unicode data terms |
| `writeable` | `0.6.2` | `Unicode-3.0` | Unicode data terms |
| `yoke` | `0.8.1` | `Unicode-3.0` | Unicode data terms |
| `yoke-derive` | `0.8.1` | `Unicode-3.0` | Unicode data terms |
| `zerofrom` | `0.1.6` | `Unicode-3.0` | Unicode data terms |
| `zerofrom-derive` | `0.1.6` | `Unicode-3.0` | Unicode data terms |
| `zerotrie` | `0.2.3` | `Unicode-3.0` | Unicode data terms |
| `zerovec` | `0.11.5` | `Unicode-3.0` | Unicode data terms |
| `zerovec-derive` | `0.11.2` | `Unicode-3.0` | Unicode data terms |
| `terminfo` | `0.9.0` | `WTFPL` | Public-domain-equivalent / informal |

## 7. External Cargo Crates Not Cached Locally (297 Pending Verification)

<details>
<summary>Expand all 297 uncached Cargo.lock packages</summary>

- `aead@0.6.1`
- `aes@0.9.4`
- `aes-gcm@0.11.1`
- `alloca@0.4.0`
- `alsa@0.9.1`
- `alsa-sys@0.3.1`
- `android_system_properties@0.1.5`
- `anes@0.1.6`
- `approx@0.5.1`
- `argon2@0.6.0`
- `async-broadcast@0.7.2`
- `async-channel@2.5.0`
- `async-executor@1.14.0`
- `async-io@2.6.0`
- `async-process@2.5.0`
- `async-recursion@1.2.0`
- `async-signal@0.2.14`
- `async-task@4.7.1`
- `base16ct@1.0.0`
- `base64ct@1.8.3`
- `bcrypt-pbkdf@0.11.0`
- `bindgen@0.72.1`
- `blake2@0.11.0`
- `block-padding@0.4.2`
- `block2@0.6.2`
- `blocking@1.7.0`
- `blowfish@0.10.0`
- `bumpalo@3.19.1`
- `cast@0.3.0`
- `cbc@0.2.1`
- `cesu8@1.1.0`
- `cexpr@0.6.0`
- `ciborium@0.2.2`
- `ciborium-io@0.2.2`
- `ciborium-ll@0.2.2`
- `cipher@0.5.2`
- `clang-sys@1.9.1`
- `combine@4.6.7`
- `concurrent-queue@2.5.0`
- `cookie@0.18.3`
- `cookie_store@0.22.1`
- `core-foundation@0.10.1`
- `core-foundation@0.9.4`
- `core-foundation-sys@0.8.7`
- `core-graphics@0.23.2`
- `core-graphics-types@0.1.3`
- `coreaudio-rs@0.11.3`
- `coreaudio-sys@0.2.18`
- `cpubits@0.1.1`
- `criterion@0.8.2`
- `criterion-plot@0.8.2`
- `crossbeam-channel@0.5.15`
- `crunchy@0.2.4`
- `crypto-bigint@0.7.10`
- `ctr@0.10.1`
- `curve25519-dalek@5.1.0`
- `curve25519-dalek-derive@0.1.1`
- `delegate@0.13.5`
- `der@0.8.3`
- `des@0.9.0`
- `diff@0.1.13`
- `dispatch2@0.3.0`
- `ecdsa@0.17.1`
- `ed25519@3.0.0`
- `ed25519-dalek@3.0.0`
- `elliptic-curve@0.14.3`
- `endi@1.1.1`
- `enum_dispatch@0.3.13`
- `enumflags2@0.7.12`
- `enumflags2_derive@0.7.12`
- `errno@0.3.14`
- `ff@0.14.0`
- `fiat-crypto@0.3.0`
- `fontconfig-parser@0.5.8`
- `foreign-types@0.3.2`
- `foreign-types@0.5.0`
- `foreign-types-macros@0.2.3`
- `foreign-types-shared@0.1.1`
- `foreign-types-shared@0.3.1`
- `futures-lite@2.6.1`
- `futures-timer@3.0.4`
- `generic-array@1.4.2`
- `gethostname@1.1.0`
- `ghash@0.6.0`
- `glob@0.3.3`
- `global-hotkey@0.7.0`
- `group@0.14.0`
- `hermit-abi@0.5.3`
- `hex-literal@1.1.0`
- `hkdf@0.13.0`
- `iana-time-zone@0.1.64`
- `iana-time-zone-haiku@0.1.2`
- `id-arena@2.3.0`
- `inout@0.2.5`
- `is-docker@0.2.0`
- `is-wsl@0.4.0`
- `jni@0.21.1`
- `jni@0.22.4`
- `jni-macros@0.22.4`
- `jni-sys@0.3.1`
- `jni-sys@0.4.1`
- `jni-sys-macros@0.4.1`
- `js-sys@0.3.99`
- `keccak@0.2.2`
- `kem@0.3.0`
- `keyboard-types@0.7.0`
- `leb128fmt@0.1.0`
- `libloading@0.8.9`
- `libredox@0.1.12`
- `linux-raw-sys@0.11.0`
- `linux-raw-sys@0.4.15`
- `mach2@0.4.3`
- `md5@0.8.1`
- `memoffset@0.9.1`
- `ml-kem@0.3.4`
- `module-lattice@0.2.4`
- `ndk@0.8.0`
- `ndk-context@0.1.1`
- `ndk-sys@0.5.0+25.2.9519653`
- `nix@0.29.0`
- `nix@0.31.3`
- `num-bigint@0.5.1`
- `num_enum@0.7.6`
- `num_enum_derive@0.7.6`
- `num_threads@0.1.7`
- `objc2@0.6.4`
- `objc2-app-kit@0.3.2`
- `objc2-cloud-kit@0.3.2`
- `objc2-core-data@0.3.2`
- `objc2-core-foundation@0.3.2`
- `objc2-core-graphics@0.3.2`
- `objc2-core-image@0.3.2`
- `objc2-core-location@0.3.2`
- `objc2-core-text@0.3.2`
- `objc2-core-video@0.3.2`
- `objc2-encode@4.1.0`
- `objc2-foundation@0.3.2`
- `objc2-io-surface@0.3.2`
- `objc2-quartz-core@0.3.2`
- `objc2-user-notifications@0.3.2`
- `oboe@0.6.1`
- `oboe-sys@0.6.1`
- `oorandom@11.1.5`
- `openssl@0.10.81`
- `openssl-macros@0.1.1`
- `openssl-probe@0.2.1`
- `openssl-src@300.6.1+3.6.3`
- `openssl-sys@0.9.117`
- `ordered-stream@0.2.0`
- `p256@0.14.0`
- `p384@0.14.0`
- `p521@0.14.1`
- `page_size@0.6.0`
- `pageant@0.2.5`
- `password-hash@0.6.1`
- `pathdiff@0.2.3`
- `pbkdf2@0.13.0`
- `pem-rfc7468@1.0.0`
- `phc@0.6.1`
- `piper@0.2.5`
- `pkcs5@0.8.1`
- `pkcs8@0.11.0`
- `plotters@0.3.7`
- `plotters-backend@0.3.7`
- `plotters-svg@0.3.7`
- `polling@3.11.0`
- `poly1305@0.9.1`
- `polyval@0.7.3`
- `portable-atomic-util@0.2.8`
- `pretty_assertions@1.4.1`
- `prettyplease@0.2.37`
- `primefield@0.14.0`
- `primeorder@0.14.0`
- `proc-macro-crate@3.5.0`
- `r-efi@5.3.0`
- `redox_syscall@0.5.18`
- `redox_syscall@0.7.0`
- `redox_users@0.4.6`
- `relative-path@1.9.3`
- `rfc6979@0.6.0`
- `roxmltree@0.20.0`
- `rsqlite-vfs@0.1.1`
- `rstest@0.26.1`
- `rstest_macros@0.26.1`
- `russh@0.65.0`
- `russh-cryptovec@0.62.0`
- `russh-util@0.52.0`
- `rustix@0.38.44`
- `rustix@1.1.3`
- `rustls-platform-verifier-android@0.1.1`
- `salsa20@0.11.0`
- `scrypt@0.12.0`
- `sec1@0.8.1`
- `security-framework@3.6.0`
- `security-framework-sys@2.16.0`
- `serde_repr@0.1.21`
- `serdect@0.4.3`
- `sha1@0.11.0`
- `sha3@0.12.0`
- `shake@0.1.0`
- `signal-hook@0.3.18`
- `signal-hook-mio@0.2.5`
- `signal-hook-registry@1.4.8`
- `signature@3.0.0`
- `simd_cesu8@1.1.1`
- `simdutf8@0.1.5`
- `spki@0.8.1`
- `sponge-cursor@0.1.0`
- `sqlite-wasm-rs@0.5.5`
- `ssh-cipher@0.3.0`
- `ssh-encoding@0.3.0`
- `ssh-key@0.7.0-rc.11`
- `system-configuration@0.6.1`
- `system-configuration-sys@0.6.0`
- `termios@0.3.3`
- `tikv-jemalloc-ctl@0.6.1`
- `tikv-jemalloc-sys@0.6.1+5.3.0-1-ge13ca993e8ccb9ba9847cc330696e02839f328f7`
- `tikv-jemallocator@0.6.1`
- `tinytemplate@1.2.1`
- `toml_datetime@1.1.1+spec-1.1.0`
- `toml_edit@0.25.15+spec-1.1.0`
- `toml_parser@1.1.3+spec-1.1.0`
- `uds_windows@1.2.1`
- `unicode-xid@0.2.6`
- `universal-hash@0.6.1`
- `ureq@3.5.1`
- `ureq-proto@0.7.1`
- `utf8-zero@0.8.1`
- `wasi@0.11.1+wasi-snapshot-preview1`
- `wasip2@1.0.1+wasi-0.2.4`
- `wasip3@0.4.0+wasi-0.3.0-rc-2026-01-06`
- `wasm-bindgen@0.2.122`
- `wasm-bindgen-futures@0.4.72`
- `wasm-bindgen-macro@0.2.122`
- `wasm-bindgen-macro-support@0.2.122`
- `wasm-bindgen-shared@0.2.122`
- `wasm-encoder@0.244.0`
- `wasm-metadata@0.244.0`
- `wasm-streams@0.4.2`
- `wasm-streams@0.5.0`
- `wasmparser@0.244.0`
- `web-sys@0.3.99`
- `web-time@1.1.0`
- `webpki-root-certs@1.0.10`
- `winapi-i686-pc-windows-gnu@0.4.0`
- `winapi-x86_64-pc-windows-gnu@0.4.0`
- `windows@0.62.2`
- `windows-collections@0.3.2`
- `windows-core@0.62.2`
- `windows-future@0.3.2`
- `windows-implement@0.60.2`
- `windows-interface@0.59.3`
- `windows-numerics@0.3.1`
- `windows-sys@0.45.0`
- `windows-sys@0.52.0`
- `windows-targets@0.42.2`
- `windows-threading@0.2.1`
- `windows_aarch64_gnullvm@0.42.2`
- `windows_aarch64_gnullvm@0.48.5`
- `windows_aarch64_gnullvm@0.52.6`
- `windows_aarch64_msvc@0.42.2`
- `windows_aarch64_msvc@0.48.5`
- `windows_aarch64_msvc@0.52.6`
- `windows_i686_gnu@0.42.2`
- `windows_i686_gnu@0.48.5`
- `windows_i686_gnu@0.52.6`
- `windows_i686_gnullvm@0.52.6`
- `windows_i686_msvc@0.42.2`
- `windows_i686_msvc@0.48.5`
- `windows_i686_msvc@0.52.6`
- `windows_x86_64_gnu@0.42.2`
- `windows_x86_64_gnu@0.48.5`
- `windows_x86_64_gnu@0.52.6`
- `windows_x86_64_gnullvm@0.42.2`
- `windows_x86_64_msvc@0.42.2`
- `windows_x86_64_msvc@0.48.5`
- `windows_x86_64_msvc@0.52.6`
- `winnow@1.0.4`
- `wit-bindgen@0.46.0`
- `wit-bindgen@0.51.0`
- `wit-bindgen-core@0.51.0`
- `wit-bindgen-rust@0.51.0`
- `wit-bindgen-rust-macro@0.51.0`
- `wit-component@0.244.0`
- `wit-parser@0.244.0`
- `wnaf@0.14.1`
- `x11rb@0.13.2`
- `x11rb-protocol@0.13.2`
- `xattr@1.6.1`
- `xkeysym@0.2.1`
- `zbus@5.19.0`
- `zbus_macros@5.19.0`
- `zbus_names@4.3.4`
- `zcheapstr@1.1.0`
- `zvariant@5.15.0`
- `zvariant_derive@5.15.0`
- `zvariant_utils@4.2.0`

</details>

## 8. Full Inspected Registry Crate Inventory (649 Crates)

<details>
<summary>Expand full inspected crate-to-license table</summary>

| Crate | Version | License |
| --- | --- | --- |
| `adler2` | `2.0.1` | `0BSD OR MIT OR Apache-2.0` |
| `adobe-cmap-parser` | `0.4.1` | `MIT` |
| `aes` | `0.8.4` | `MIT OR Apache-2.0` |
| `ahash` | `0.8.12` | `MIT OR Apache-2.0` |
| `aho-corasick` | `1.1.4` | `Unlicense OR MIT` |
| `aliasable` | `0.1.3` | `MIT` |
| `allocator-api2` | `0.2.21` | `MIT OR Apache-2.0` |
| `anstream` | `1.0.0` | `MIT OR Apache-2.0` |
| `anstyle` | `1.0.13` | `MIT OR Apache-2.0` |
| `anstyle-parse` | `1.0.0` | `MIT OR Apache-2.0` |
| `anstyle-query` | `1.1.5` | `MIT OR Apache-2.0` |
| `anstyle-wincon` | `3.0.11` | `MIT OR Apache-2.0` |
| `anyhow` | `1.0.104` | `MIT OR Apache-2.0` |
| `anymap3` | `1.0.1` | `BlueOak-1.0.0 OR MIT OR Apache-2.0` |
| `arboard` | `3.6.1` | `MIT OR Apache-2.0` |
| `arc-swap` | `1.9.2` | `MIT OR Apache-2.0` |
| `arrayref` | `0.3.9` | `BSD-2-Clause` |
| `arrayvec` | `0.7.6` | `MIT OR Apache-2.0` |
| `async-compression` | `0.4.41` | `MIT OR Apache-2.0` |
| `async-lock` | `3.4.2` | `Apache-2.0 OR MIT` |
| `async-stream` | `0.3.6` | `MIT` |
| `async-stream-impl` | `0.3.6` | `MIT` |
| `async-trait` | `0.1.92` | `MIT OR Apache-2.0` |
| `atomic` | `0.6.1` | `Apache-2.0/MIT` |
| `atomic-waker` | `1.1.2` | `Apache-2.0 OR MIT` |
| `autocfg` | `1.5.0` | `Apache-2.0 OR MIT` |
| `aws-config` | `1.9.0` | `Apache-2.0` |
| `aws-credential-types` | `1.3.0` | `Apache-2.0` |
| `aws-lc-rs` | `1.18.1` | `ISC AND (Apache-2.0 OR ISC)` |
| `aws-lc-sys` | `0.45.0` | `ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)` |
| `aws-runtime` | `1.8.1` | `Apache-2.0` |
| `aws-sdk-bedrock` | `1.148.0` | `Apache-2.0` |
| `aws-sdk-bedrockruntime` | `1.136.0` | `Apache-2.0` |
| `aws-sdk-sso` | `1.103.0` | `Apache-2.0` |
| `aws-sdk-ssooidc` | `1.105.0` | `Apache-2.0` |
| `aws-sdk-sts` | `1.108.0` | `Apache-2.0` |
| `aws-sigv4` | `1.5.1` | `Apache-2.0` |
| `aws-smithy-async` | `1.3.0` | `Apache-2.0` |
| `aws-smithy-eventstream` | `0.61.1` | `Apache-2.0` |
| `aws-smithy-http` | `0.64.0` | `Apache-2.0` |
| `aws-smithy-http-client` | `1.2.0` | `Apache-2.0` |
| `aws-smithy-json` | `0.63.0` | `Apache-2.0` |
| `aws-smithy-observability` | `0.3.0` | `Apache-2.0` |
| `aws-smithy-query` | `0.61.1` | `Apache-2.0` |
| `aws-smithy-runtime` | `1.12.0` | `Apache-2.0` |
| `aws-smithy-runtime-api` | `1.13.0` | `Apache-2.0` |
| `aws-smithy-runtime-api-macros` | `1.1.0` | `Apache-2.0` |
| `aws-smithy-schema` | `0.2.0` | `Apache-2.0` |
| `aws-smithy-types` | `1.6.1` | `Apache-2.0` |
| `aws-smithy-xml` | `0.61.1` | `Apache-2.0` |
| `aws-types` | `1.4.0` | `Apache-2.0` |
| `azure_core` | `1.0.0` | `MIT` |
| `azure_core_macros` | `1.0.0` | `MIT` |
| `azure_identity` | `1.0.0` | `MIT` |
| `base64` | `0.13.1` | `MIT/Apache-2.0` |
| `base64` | `0.22.1` | `MIT OR Apache-2.0` |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` |
| `base64-simd` | `0.8.0` | `MIT` |
| `bincode` | `1.3.3` | `MIT` |
| `bit-set` | `0.10.0` | `Apache-2.0 OR MIT` |
| `bit-set` | `0.5.3` | `MIT/Apache-2.0` |
| `bit-set` | `0.8.0` | `Apache-2.0 OR MIT` |
| `bit-vec` | `0.6.3` | `MIT/Apache-2.0` |
| `bit-vec` | `0.8.0` | `Apache-2.0 OR MIT` |
| `bit-vec` | `0.9.1` | `Apache-2.0 OR MIT` |
| `bitflags` | `1.3.2` | `MIT/Apache-2.0` |
| `bitflags` | `2.10.0` | `MIT OR Apache-2.0` |
| `bitvec` | `1.0.1` | `MIT` |
| `block-buffer` | `0.10.4` | `MIT OR Apache-2.0` |
| `block-buffer` | `0.12.0` | `MIT OR Apache-2.0` |
| `block-padding` | `0.3.3` | `MIT OR Apache-2.0` |
| `borrow-or-share` | `0.2.4` | `MIT-0` |
| `bstr` | `1.12.1` | `MIT OR Apache-2.0` |
| `bufstream` | `0.1.4` | `MIT/Apache-2.0` |
| `by_address` | `1.2.1` | `MIT OR Apache-2.0` |
| `bytecount` | `0.6.9` | `Apache-2.0/MIT` |
| `bytemuck` | `1.25.2` | `Zlib OR Apache-2.0 OR MIT` |
| `bytemuck_derive` | `1.10.2` | `Zlib OR Apache-2.0 OR MIT` |
| `byteorder` | `1.5.0` | `Unlicense OR MIT` |
| `byteorder-lite` | `0.1.0` | `Unlicense OR MIT` |
| `bytes` | `1.11.1` | `MIT` |
| `bytes-utils` | `0.1.4` | `Apache-2.0/MIT` |
| `cassowary` | `0.3.0` | `MIT / Apache-2.0` |
| `castaway` | `0.2.4` | `MIT` |
| `cbc` | `0.1.2` | `MIT OR Apache-2.0` |
| `cc` | `1.2.52` | `MIT OR Apache-2.0` |
| `cff-parser` | `0.2.0` | `MIT OR Apache-2.0` |
| `cfg-if` | `1.0.4` | `MIT OR Apache-2.0` |
| `cfg_aliases` | `0.2.1` | `MIT` |
| `chacha20` | `0.10.0` | `MIT OR Apache-2.0` |
| `chrono` | `0.4.42` | `MIT OR Apache-2.0` |
| `cipher` | `0.4.4` | `MIT OR Apache-2.0` |
| `clap` | `4.6.1` | `MIT OR Apache-2.0` |
| `clap_builder` | `4.6.0` | `MIT OR Apache-2.0` |
| `clap_derive` | `4.6.1` | `MIT OR Apache-2.0` |
| `clap_lex` | `1.1.0` | `MIT OR Apache-2.0` |
| `clipboard-win` | `5.4.1` | `BSL-1.0` |
| `cmake` | `0.1.58` | `MIT OR Apache-2.0` |
| `cmov` | `0.5.4` | `Apache-2.0 OR MIT` |
| `color_quant` | `1.1.0` | `MIT` |
| `colorchoice` | `1.0.4` | `MIT OR Apache-2.0` |
| `compact_str` | `0.8.2` | `MIT` |
| `compact_str` | `0.9.0` | `MIT` |
| `compression-codecs` | `0.4.37` | `MIT OR Apache-2.0` |
| `compression-core` | `0.4.31` | `MIT OR Apache-2.0` |
| `const-oid` | `0.10.2` | `Apache-2.0 OR MIT` |
| `convert_case` | `0.10.0` | `MIT` |
| `core_maths` | `0.1.1` | `MIT` |
| `cosmic-text` | `0.19.0` | `MIT OR Apache-2.0` |
| `cpal` | `0.15.3` | `Apache-2.0` |
| `cpufeatures` | `0.2.17` | `MIT OR Apache-2.0` |
| `cpufeatures` | `0.3.0` | `MIT OR Apache-2.0` |
| `crc32fast` | `1.5.0` | `MIT OR Apache-2.0` |
| `crossbeam-deque` | `0.8.6` | `MIT OR Apache-2.0` |
| `crossbeam-epoch` | `0.9.20` | `MIT OR Apache-2.0` |
| `crossbeam-utils` | `0.8.21` | `MIT OR Apache-2.0` |
| `crossterm` | `0.28.1` | `MIT` |
| `crossterm` | `0.29.0` | `MIT` |
| `crossterm_winapi` | `0.9.1` | `MIT` |
| `crypto-common` | `0.1.7` | `MIT OR Apache-2.0` |
| `crypto-common` | `0.2.2` | `MIT OR Apache-2.0` |
| `csscolorparser` | `0.6.2` | `MIT OR Apache-2.0` |
| `ctutils` | `0.4.8` | `Apache-2.0 OR MIT` |
| `darling` | `0.20.11` | `MIT` |
| `darling` | `0.23.0` | `MIT` |
| `darling_core` | `0.20.11` | `MIT` |
| `darling_core` | `0.23.0` | `MIT` |
| `darling_macro` | `0.20.11` | `MIT` |
| `darling_macro` | `0.23.0` | `MIT` |
| `dary_heap` | `0.3.8` | `MIT OR Apache-2.0` |
| `dasp_sample` | `0.11.0` | `MIT OR Apache-2.0` |
| `data-encoding` | `2.10.0` | `MIT` |
| `data-url` | `0.3.2` | `MIT OR Apache-2.0` |
| `deltae` | `0.3.2` | `MIT` |
| `deranged` | `0.5.5` | `MIT OR Apache-2.0` |
| `derive-new` | `0.7.0` | `MIT` |
| `derive_builder` | `0.20.2` | `MIT OR Apache-2.0` |
| `derive_builder_core` | `0.20.2` | `MIT OR Apache-2.0` |
| `derive_builder_macro` | `0.20.2` | `MIT OR Apache-2.0` |
| `derive_more` | `2.1.1` | `MIT` |
| `derive_more-impl` | `2.1.1` | `MIT` |
| `digest` | `0.10.7` | `MIT OR Apache-2.0` |
| `digest` | `0.11.3` | `MIT OR Apache-2.0` |
| `dirs` | `5.0.1` | `MIT OR Apache-2.0` |
| `dirs-sys` | `0.4.1` | `MIT OR Apache-2.0` |
| `displaydoc` | `0.2.5` | `MIT OR Apache-2.0` |
| `document-features` | `0.2.12` | `MIT OR Apache-2.0` |
| `downcast-rs` | `2.0.2` | `MIT OR Apache-2.0` |
| `dunce` | `1.0.5` | `CC0-1.0 OR MIT-0 OR Apache-2.0` |
| `dyn-clone` | `1.0.20` | `MIT OR Apache-2.0` |
| `dyn-eq` | `0.1.3` | `MPL-2.0` |
| `dyn-hash` | `1.0.0` | `MIT OR Apache-2.0` |
| `ecb` | `0.1.2` | `MIT` |
| `either` | `1.15.0` | `MIT OR Apache-2.0` |
| `email-encoding` | `0.4.4` | `MIT OR Apache-2.0` |
| `email_address` | `0.2.9` | `MIT` |
| `encoding_rs` | `0.8.35` | `(Apache-2.0 OR MIT) AND BSD-3-Clause` |
| `equivalent` | `1.0.2` | `Apache-2.0 OR MIT` |
| `erased-serde` | `0.4.10` | `MIT OR Apache-2.0` |
| `error-code` | `3.3.2` | `BSL-1.0` |
| `esaxx-rs` | `0.1.10` | `Apache-2.0` |
| `euclid` | `0.20.14` | `MIT / Apache-2.0` |
| `euclid` | `0.22.14` | `MIT OR Apache-2.0` |
| `event-listener` | `5.4.2` | `Apache-2.0 OR MIT` |
| `event-listener-strategy` | `0.5.4` | `Apache-2.0 OR MIT` |
| `fallible-iterator` | `0.3.0` | `MIT/Apache-2.0` |
| `fallible-streaming-iterator` | `0.1.9` | `MIT/Apache-2.0` |
| `fancy-regex` | `0.11.0` | `MIT` |
| `fancy-regex` | `0.18.0` | `MIT` |
| `fast-srgb8` | `1.0.0` | `MIT OR Apache-2.0 OR CC0-1.0` |
| `fastrand` | `2.3.0` | `Apache-2.0 OR MIT` |
| `fax` | `0.2.6` | `MIT` |
| `fax_derive` | `0.2.0` | `MIT` |
| `fdeflate` | `0.3.7` | `MIT OR Apache-2.0` |
| `filedescriptor` | `0.8.3` | `MIT` |
| `filetime` | `0.2.27` | `MIT/Apache-2.0` |
| `find-msvc-tools` | `0.1.7` | `MIT OR Apache-2.0` |
| `finl_unicode` | `1.4.0` | `(MIT OR Apache-2.0) AND Unicode-DFS-2016` |
| `fixedbitset` | `0.4.2` | `MIT/Apache-2.0` |
| `flate2` | `1.1.8` | `MIT OR Apache-2.0` |
| `float-cmp` | `0.9.0` | `MIT` |
| `float-ord` | `0.3.2` | `MIT / Apache-2.0` |
| `fluent-uri` | `0.4.1` | `MIT` |
| `fnv` | `1.0.7` | `Apache-2.0 / MIT` |
| `foldhash` | `0.1.5` | `Zlib` |
| `foldhash` | `0.2.0` | `Zlib` |
| `font-types` | `0.11.3` | `MIT OR Apache-2.0` |
| `font-types` | `0.12.7` | `MIT OR Apache-2.0` |
| `fontdb` | `0.23.0` | `MIT` |
| `form_urlencoded` | `1.2.3` | `MIT OR Apache-2.0` |
| `fraction` | `0.15.4` | `MIT OR Apache-2.0` |
| `fs_extra` | `1.3.0` | `MIT` |
| `funty` | `2.0.0` | `MIT` |
| `futures` | `0.3.31` | `MIT OR Apache-2.0` |
| `futures-channel` | `0.3.31` | `MIT OR Apache-2.0` |
| `futures-core` | `0.3.31` | `MIT OR Apache-2.0` |
| `futures-executor` | `0.3.31` | `MIT OR Apache-2.0` |
| `futures-io` | `0.3.31` | `MIT OR Apache-2.0` |
| `futures-macro` | `0.3.31` | `MIT OR Apache-2.0` |
| `futures-sink` | `0.3.31` | `MIT OR Apache-2.0` |
| `futures-task` | `0.3.31` | `MIT OR Apache-2.0` |
| `futures-util` | `0.3.31` | `MIT OR Apache-2.0` |
| `generic-array` | `0.14.7` | `MIT` |
| `getopts` | `0.2.24` | `MIT OR Apache-2.0` |
| `getrandom` | `0.2.16` | `MIT OR Apache-2.0` |
| `getrandom` | `0.3.4` | `MIT OR Apache-2.0` |
| `getrandom` | `0.4.1` | `MIT OR Apache-2.0` |
| `gif` | `0.14.1` | `MIT OR Apache-2.0` |
| `globset` | `0.4.18` | `Unlicense OR MIT` |
| `h2` | `0.4.19` | `MIT` |
| `half` | `2.7.1` | `MIT OR Apache-2.0` |
| `harfrust` | `0.5.2` | `MIT` |
| `hashbrown` | `0.15.5` | `MIT OR Apache-2.0` |
| `hashbrown` | `0.16.1` | `MIT OR Apache-2.0` |
| `hashbrown` | `0.17.1` | `MIT OR Apache-2.0` |
| `hashlink` | `0.12.2` | `MIT OR Apache-2.0` |
| `heck` | `0.4.1` | `MIT OR Apache-2.0` |
| `heck` | `0.5.0` | `MIT OR Apache-2.0` |
| `hex` | `0.4.3` | `MIT OR Apache-2.0` |
| `hmac` | `0.13.0` | `MIT OR Apache-2.0` |
| `http` | `0.2.12` | `MIT OR Apache-2.0` |
| `http` | `1.4.0` | `MIT OR Apache-2.0` |
| `http-body` | `0.4.6` | `MIT` |
| `http-body` | `1.0.1` | `MIT` |
| `http-body-util` | `0.1.3` | `MIT` |
| `httparse` | `1.10.1` | `MIT OR Apache-2.0` |
| `httpdate` | `1.0.3` | `MIT OR Apache-2.0` |
| `hybrid-array` | `0.4.15` | `MIT OR Apache-2.0` |
| `hyper` | `1.8.1` | `MIT` |
| `hyper-rustls` | `0.27.7` | `Apache-2.0 OR ISC OR MIT` |
| `hyper-util` | `0.1.19` | `MIT` |
| `icu_collections` | `2.1.1` | `Unicode-3.0` |
| `icu_locale_core` | `2.1.1` | `Unicode-3.0` |
| `icu_normalizer` | `2.1.1` | `Unicode-3.0` |
| `icu_normalizer_data` | `2.1.1` | `Unicode-3.0` |
| `icu_properties` | `2.1.2` | `Unicode-3.0` |
| `icu_properties_data` | `2.1.2` | `Unicode-3.0` |
| `icu_provider` | `2.1.1` | `Unicode-3.0` |
| `icy_sixel` | `0.5.0` | `MIT OR Apache-2.0` |
| `ident_case` | `1.0.1` | `MIT/Apache-2.0` |
| `idna` | `1.1.0` | `MIT OR Apache-2.0` |
| `idna_adapter` | `1.2.1` | `Apache-2.0 OR MIT` |
| `ignore` | `0.4.25` | `Unlicense OR MIT` |
| `image` | `0.25.9` | `MIT OR Apache-2.0` |
| `image-webp` | `0.2.4` | `MIT OR Apache-2.0` |
| `imagesize` | `0.14.0` | `MIT` |
| `imap` | `3.0.0-alpha.15` | `Apache-2.0 OR MIT` |
| `imap-proto` | `0.16.6` | `MIT/Apache-2.0` |
| `indexmap` | `2.13.0` | `Apache-2.0 OR MIT` |
| `indoc` | `2.0.7` | `MIT OR Apache-2.0` |
| `inout` | `0.1.4` | `MIT OR Apache-2.0` |
| `instability` | `0.3.11` | `MIT` |
| `inventory` | `0.3.24` | `MIT OR Apache-2.0` |
| `ipnet` | `2.11.0` | `MIT OR Apache-2.0` |
| `iri-string` | `0.7.10` | `MIT OR Apache-2.0` |
| `is_terminal_polyfill` | `1.70.2` | `MIT OR Apache-2.0` |
| `itertools` | `0.13.0` | `MIT OR Apache-2.0` |
| `itertools` | `0.14.0` | `MIT OR Apache-2.0` |
| `itoa` | `1.0.17` | `MIT OR Apache-2.0` |
| `jobserver` | `0.1.34` | `MIT OR Apache-2.0` |
| `json5` | `1.3.1` | `MIT` |
| `jsonschema` | `0.49.3` | `MIT` |
| `jsonschema-regex` | `0.49.3` | `MIT` |
| `jsonschema-value` | `0.49.3` | `MIT` |
| `kasuari` | `0.4.12` | `MIT OR Apache-2.0` |
| `kurbo` | `0.13.1` | `Apache-2.0 OR MIT` |
| `lab` | `0.11.0` | `MIT` |
| `lazy_static` | `1.5.0` | `MIT OR Apache-2.0` |
| `lettre` | `0.11.26` | `MIT` |
| `libc` | `0.2.191` | `MIT OR Apache-2.0` |
| `libm` | `0.2.15` | `MIT` |
| `libsqlite3-sys` | `0.39.1` | `MIT` |
| `line-clipping` | `0.3.5` | `MIT OR Apache-2.0` |
| `linebender_resource_handle` | `0.1.1` | `Apache-2.0 OR MIT` |
| `litemap` | `0.8.1` | `Unicode-3.0` |
| `litrs` | `1.0.0` | `MIT OR Apache-2.0` |
| `lock_api` | `0.4.14` | `MIT OR Apache-2.0` |
| `log` | `0.4.29` | `MIT OR Apache-2.0` |
| `logos` | `0.16.1` | `MIT OR Apache-2.0` |
| `logos-codegen` | `0.16.1` | `MIT OR Apache-2.0` |
| `logos-derive` | `0.16.1` | `MIT OR Apache-2.0` |
| `lopdf` | `0.42.0` | `MIT` |
| `lru` | `0.12.5` | `MIT` |
| `lru` | `0.16.3` | `MIT` |
| `lru-slab` | `0.1.2` | `MIT OR Apache-2.0 OR Zlib` |
| `mac_address` | `1.1.8` | `MIT OR Apache-2.0` |
| `macro_rules_attribute` | `0.2.2` | `Apache-2.0 OR MIT OR Zlib` |
| `macro_rules_attribute-proc_macro` | `0.2.2` | `Apache-2.0 OR MIT OR Zlib` |
| `mail-parser` | `0.9.4` | `Apache-2.0 OR MIT` |
| `maplit` | `1.0.2` | `MIT/Apache-2.0` |
| `matrixmultiply` | `0.3.10` | `MIT/Apache-2.0` |
| `md-5` | `0.10.6` | `MIT OR Apache-2.0` |
| `mdwright-latex` | `0.1.3` | `MIT OR Apache-2.0` |
| `memchr` | `2.7.6` | `Unlicense OR MIT` |
| `memmap2` | `0.9.11` | `MIT OR Apache-2.0` |
| `memmem` | `0.1.1` | `MIT/Apache-2.0` |
| `memo-map` | `0.3.3` | `Apache-2.0` |
| `micromap` | `0.3.0` | `MIT` |
| `mime` | `0.3.17` | `MIT OR Apache-2.0` |
| `mime_guess` | `2.0.5` | `MIT` |
| `minijinja` | `2.21.0` | `Apache-2.0` |
| `minimal-lexical` | `0.2.1` | `MIT/Apache-2.0` |
| `miniz_oxide` | `0.8.9` | `MIT OR Zlib OR Apache-2.0` |
| `mio` | `1.2.5` | `MIT` |
| `monostate` | `0.1.18` | `MIT OR Apache-2.0` |
| `monostate-impl` | `0.1.18` | `MIT OR Apache-2.0` |
| `moxcms` | `0.7.11` | `BSD-3-Clause OR Apache-2.0` |
| `native-tls` | `0.2.18` | `MIT OR Apache-2.0` |
| `ndarray` | `0.17.2` | `MIT OR Apache-2.0` |
| `nom` | `7.1.3` | `MIT` |
| `nom` | `8.0.0` | `MIT` |
| `nom-language` | `0.1.0` | `MIT` |
| `num` | `0.4.3` | `MIT OR Apache-2.0` |
| `num-bigint` | `0.4.8` | `MIT OR Apache-2.0` |
| `num-cmp` | `0.1.0` | `MIT/Apache-2.0` |
| `num-complex` | `0.4.6` | `MIT OR Apache-2.0` |
| `num-conv` | `0.2.0` | `MIT OR Apache-2.0` |
| `num-derive` | `0.4.2` | `MIT OR Apache-2.0` |
| `num-integer` | `0.1.46` | `MIT OR Apache-2.0` |
| `num-iter` | `0.1.46` | `MIT OR Apache-2.0` |
| `num-rational` | `0.4.2` | `MIT OR Apache-2.0` |
| `num-traits` | `0.2.19` | `MIT OR Apache-2.0` |
| `once_cell` | `1.21.4` | `MIT OR Apache-2.0` |
| `once_cell_polyfill` | `1.70.2` | `MIT OR Apache-2.0` |
| `onig` | `6.5.1` | `MIT` |
| `onig_sys` | `69.9.1` | `MIT` |
| `open` | `5.3.3` | `MIT` |
| `option-ext` | `0.2.0` | `MPL-2.0` |
| `ordered-float` | `4.6.0` | `MIT` |
| `ordered-float` | `5.3.0` | `MIT` |
| `ouroboros` | `0.18.5` | `MIT OR Apache-2.0` |
| `ouroboros_macro` | `0.18.5` | `MIT OR Apache-2.0` |
| `outref` | `0.5.2` | `MIT` |
| `palette` | `0.7.6` | `MIT OR Apache-2.0` |
| `palette_derive` | `0.7.6` | `MIT OR Apache-2.0` |
| `parking` | `2.2.1` | `Apache-2.0 OR MIT` |
| `parking_lot` | `0.12.5` | `MIT OR Apache-2.0` |
| `parking_lot_core` | `0.9.12` | `MIT OR Apache-2.0` |
| `paste` | `1.0.15` | `MIT OR Apache-2.0` |
| `pastey` | `0.2.3` | `MIT OR Apache-2.0` |
| `pdf-extract` | `0.12.0` | `MIT` |
| `percent-encoding` | `2.3.2` | `MIT OR Apache-2.0` |
| `pest` | `2.8.5` | `MIT OR Apache-2.0` |
| `pest_derive` | `2.8.5` | `MIT OR Apache-2.0` |
| `pest_generator` | `2.8.5` | `MIT OR Apache-2.0` |
| `pest_meta` | `2.8.5` | `MIT OR Apache-2.0` |
| `phf` | `0.11.3` | `MIT` |
| `phf_codegen` | `0.11.3` | `MIT` |
| `phf_generator` | `0.11.3` | `MIT` |
| `phf_macros` | `0.11.3` | `MIT` |
| `phf_shared` | `0.11.3` | `MIT` |
| `pico-args` | `0.5.0` | `MIT` |
| `pin-project` | `1.1.11` | `Apache-2.0 OR MIT` |
| `pin-project-internal` | `1.1.11` | `Apache-2.0 OR MIT` |
| `pin-project-lite` | `0.2.16` | `Apache-2.0 OR MIT` |
| `pin-utils` | `0.1.0` | `MIT OR Apache-2.0` |
| `pkg-config` | `0.3.32` | `MIT OR Apache-2.0` |
| `png` | `0.17.16` | `MIT OR Apache-2.0` |
| `png` | `0.18.1` | `MIT OR Apache-2.0` |
| `polycool` | `0.4.0` | `MIT OR Apache-2.0` |
| `pom` | `1.1.0` | `MIT` |
| `portable-atomic` | `1.13.0` | `Apache-2.0 OR MIT` |
| `postscript` | `0.14.1` | `Apache-2.0/MIT` |
| `potential_utf` | `0.1.4` | `Unicode-3.0` |
| `powerfmt` | `0.2.0` | `MIT OR Apache-2.0` |
| `ppv-lite86` | `0.2.21` | `MIT OR Apache-2.0` |
| `primal-check` | `0.3.4` | `MIT OR Apache-2.0` |
| `proc-macro2` | `1.0.106` | `MIT OR Apache-2.0` |
| `proc-macro2-diagnostics` | `0.10.1` | `MIT/Apache-2.0` |
| `proctitle` | `0.1.1` | `MIT` |
| `prost` | `0.14.4` | `Apache-2.0` |
| `prost-derive` | `0.14.4` | `Apache-2.0` |
| `pulldown-cmark` | `0.12.2` | `MIT` |
| `pulldown-cmark-escape` | `0.11.0` | `MIT` |
| `pxfm` | `0.1.27` | `BSD-3-Clause OR Apache-2.0` |
| `qrcode` | `0.14.1` | `MIT OR Apache-2.0` |
| `quantette` | `0.5.1` | `MIT OR Apache-2.0` |
| `quick-error` | `2.0.1` | `MIT/Apache-2.0` |
| `quinn` | `0.11.9` | `MIT OR Apache-2.0` |
| `quinn-proto` | `0.11.19` | `MIT OR Apache-2.0` |
| `quinn-udp` | `0.5.16` | `MIT OR Apache-2.0` |
| `quote` | `1.0.45` | `MIT OR Apache-2.0` |
| `quoted_printable` | `0.5.1` | `0BSD` |
| `radium` | `0.7.0` | `MIT` |
| `rand` | `0.10.1` | `MIT OR Apache-2.0` |
| `rand` | `0.8.6` | `MIT OR Apache-2.0` |
| `rand` | `0.9.3` | `MIT OR Apache-2.0` |
| `rand_chacha` | `0.3.1` | `MIT OR Apache-2.0` |
| `rand_chacha` | `0.9.0` | `MIT OR Apache-2.0` |
| `rand_core` | `0.10.1` | `MIT OR Apache-2.0` |
| `rand_core` | `0.6.4` | `MIT OR Apache-2.0` |
| `rand_core` | `0.9.3` | `MIT OR Apache-2.0` |
| `rand_distr` | `0.6.0` | `MIT OR Apache-2.0` |
| `rand_pcg` | `0.10.2` | `MIT OR Apache-2.0` |
| `rand_xoshiro` | `0.7.0` | `MIT OR Apache-2.0` |
| `rangemap` | `1.7.1` | `MIT/Apache-2.0` |
| `ratatui` | `0.29.0` | `MIT` |
| `ratatui` | `0.30.0` | `MIT` |
| `ratatui-crossterm` | `0.1.0` | `MIT` |
| `ratatui-image` | `10.0.6` | `MIT` |
| `ratatui-macros` | `0.7.0` | `MIT` |
| `ratatui-termwiz` | `0.1.0` | `MIT` |
| `rawpointer` | `0.2.1` | `MIT/Apache-2.0` |
| `rayon` | `1.11.0` | `MIT OR Apache-2.0` |
| `rayon-cond` | `0.4.0` | `Apache-2.0/MIT` |
| `rayon-core` | `1.13.0` | `MIT OR Apache-2.0` |
| `read-fonts` | `0.37.0` | `MIT OR Apache-2.0` |
| `read-fonts` | `0.41.0` | `MIT OR Apache-2.0` |
| `ref-cast` | `1.0.25` | `MIT OR Apache-2.0` |
| `ref-cast-impl` | `1.0.25` | `MIT OR Apache-2.0` |
| `referencing` | `0.49.3` | `MIT` |
| `regex` | `1.12.2` | `MIT OR Apache-2.0` |
| `regex-automata` | `0.4.16` | `MIT OR Apache-2.0` |
| `regex-lite` | `0.1.9` | `MIT OR Apache-2.0` |
| `regex-syntax` | `0.8.11` | `MIT OR Apache-2.0` |
| `relative-path` | `2.0.1` | `MIT OR Apache-2.0` |
| `reqwest` | `0.12.28` | `MIT OR Apache-2.0` |
| `reqwest` | `0.13.4` | `MIT OR Apache-2.0` |
| `resvg` | `0.46.0` | `Apache-2.0 OR MIT` |
| `resvg` | `0.47.0` | `Apache-2.0 OR MIT` |
| `rgb` | `0.8.52` | `MIT` |
| `ring` | `0.17.14` | `Apache-2.0 AND ISC` |
| `roxmltree` | `0.21.1` | `MIT OR Apache-2.0` |
| `rquickjs` | `0.14.0` | `MIT` |
| `rquickjs-core` | `0.14.0` | `MIT` |
| `rquickjs-sys` | `0.14.0` | `MIT` |
| `rusqlite` | `0.41.1` | `MIT` |
| `rustc-hash` | `2.1.2` | `Apache-2.0 OR MIT` |
| `rustc_version` | `0.4.1` | `MIT OR Apache-2.0` |
| `rustfft` | `6.4.1` | `MIT OR Apache-2.0` |
| `rustls` | `0.23.46` | `Apache-2.0 OR ISC OR MIT` |
| `rustls-native-certs` | `0.8.3` | `Apache-2.0 OR ISC OR MIT` |
| `rustls-pki-types` | `1.13.2` | `MIT OR Apache-2.0` |
| `rustls-platform-verifier` | `0.7.0` | `MIT OR Apache-2.0` |
| `rustls-webpki` | `0.103.16` | `ISC` |
| `rustversion` | `1.0.22` | `MIT OR Apache-2.0` |
| `rustybuzz` | `0.20.1` | `MIT` |
| `ryu` | `1.0.22` | `Apache-2.0 OR BSL-1.0` |
| `safe_arch` | `0.9.3` | `Zlib OR Apache-2.0 OR MIT` |
| `safetensors` | `0.8.0` | `Apache-2.0` |
| `same-file` | `1.0.6` | `Unlicense/MIT` |
| `scan_fmt` | `0.2.6` | `MIT` |
| `schannel` | `0.1.28` | `MIT` |
| `scopeguard` | `1.2.0` | `MIT OR Apache-2.0` |
| `self_cell` | `1.3.0` | `Apache-2.0 OR GPL-2.0-only` |
| `semver` | `1.0.27` | `MIT OR Apache-2.0` |
| `serde` | `1.0.228` | `MIT OR Apache-2.0` |
| `serde_core` | `1.0.228` | `MIT OR Apache-2.0` |
| `serde_derive` | `1.0.228` | `MIT OR Apache-2.0` |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` |
| `serde_spanned` | `0.6.9` | `MIT OR Apache-2.0` |
| `serde_urlencoded` | `0.7.1` | `MIT/Apache-2.0` |
| `serde_yaml` | `0.9.34+deprecated` | `MIT OR Apache-2.0` |
| `sha1` | `0.10.6` | `MIT OR Apache-2.0` |
| `sha1_smol` | `1.0.1` | `BSD-3-Clause` |
| `sha2` | `0.10.9` | `MIT OR Apache-2.0` |
| `sha2` | `0.11.0` | `MIT OR Apache-2.0` |
| `shlex` | `1.3.0` | `MIT OR Apache-2.0` |
| `simd-adler32` | `0.3.8` | `MIT` |
| `similar` | `2.7.0` | `Apache-2.0` |
| `simplecss` | `0.2.2` | `Apache-2.0 OR MIT` |
| `siphasher` | `1.0.1` | `MIT/Apache-2.0` |
| `skrifa` | `0.40.0` | `MIT OR Apache-2.0` |
| `skrifa` | `0.44.0` | `MIT OR Apache-2.0` |
| `slab` | `0.4.11` | `MIT` |
| `slotmap` | `1.1.1` | `Zlib` |
| `smallvec` | `1.15.1` | `MIT OR Apache-2.0` |
| `smol_str` | `0.3.2` | `MIT OR Apache-2.0` |
| `socket2` | `0.6.5` | `MIT OR Apache-2.0` |
| `spm_precompiled` | `0.1.4` | `Apache-2.0` |
| `stable_deref_trait` | `1.2.1` | `MIT OR Apache-2.0` |
| `static_assertions` | `1.1.0` | `MIT OR Apache-2.0` |
| `strength_reduce` | `0.2.4` | `MIT OR Apache-2.0` |
| `strict-num` | `0.1.1` | `MIT` |
| `string-interner` | `0.20.0` | `MIT/Apache-2.0` |
| `stringprep` | `0.1.5` | `MIT/Apache-2.0` |
| `strsim` | `0.11.1` | `MIT` |
| `strum` | `0.26.3` | `MIT` |
| `strum` | `0.27.2` | `MIT` |
| `strum` | `0.28.0` | `MIT` |
| `strum_macros` | `0.26.4` | `MIT` |
| `strum_macros` | `0.27.2` | `MIT` |
| `strum_macros` | `0.28.0` | `MIT` |
| `subtle` | `2.6.1` | `BSD-3-Clause` |
| `svgtypes` | `0.16.1` | `Apache-2.0 OR MIT` |
| `swash` | `0.2.10` | `Apache-2.0 OR MIT` |
| `syn` | `1.0.109` | `MIT OR Apache-2.0` |
| `syn` | `2.0.117` | `MIT OR Apache-2.0` |
| `syn` | `3.0.3` | `MIT OR Apache-2.0` |
| `sync_wrapper` | `1.0.2` | `Apache-2.0` |
| `synstructure` | `0.13.2` | `MIT` |
| `syntect` | `5.3.0` | `MIT` |
| `sys-locale` | `0.3.2` | `MIT OR Apache-2.0` |
| `tap` | `1.0.1` | `MIT` |
| `tar` | `0.4.46` | `MIT OR Apache-2.0` |
| `tempfile` | `3.24.0` | `MIT OR Apache-2.0` |
| `terminal-colorsaurus` | `1.0.3` | `MIT OR Apache-2.0` |
| `terminal-trx` | `0.2.6` | `MIT OR Apache-2.0` |
| `terminfo` | `0.9.0` | `WTFPL` |
| `termwiz` | `0.23.3` | `MIT` |
| `thiserror` | `1.0.69` | `MIT OR Apache-2.0` |
| `thiserror` | `2.0.19` | `MIT OR Apache-2.0` |
| `thiserror-impl` | `1.0.69` | `MIT OR Apache-2.0` |
| `thiserror-impl` | `2.0.19` | `MIT OR Apache-2.0` |
| `tiff` | `0.10.3` | `MIT` |
| `time` | `0.3.47` | `MIT OR Apache-2.0` |
| `time-core` | `0.1.8` | `MIT OR Apache-2.0` |
| `time-macros` | `0.2.27` | `MIT OR Apache-2.0` |
| `tiny-skia` | `0.11.4` | `BSD-3-Clause` |
| `tiny-skia` | `0.12.0` | `BSD-3-Clause` |
| `tiny-skia-path` | `0.11.4` | `BSD-3-Clause` |
| `tiny-skia-path` | `0.12.0` | `BSD-3-Clause` |
| `tinystr` | `0.8.2` | `Unicode-3.0` |
| `tinyvec` | `1.10.0` | `Zlib OR Apache-2.0 OR MIT` |
| `tinyvec_macros` | `0.1.1` | `MIT OR Apache-2.0 OR Zlib` |
| `tokenizers` | `0.21.4` | `Apache-2.0` |
| `tokio` | `1.51.6` | `MIT` |
| `tokio-macros` | `2.7.2` | `MIT` |
| `tokio-rustls` | `0.26.4` | `MIT OR Apache-2.0` |
| `tokio-stream` | `0.1.18` | `MIT` |
| `tokio-tungstenite` | `0.24.0` | `MIT` |
| `tokio-util` | `0.7.18` | `MIT` |
| `toml` | `0.8.2` | `MIT OR Apache-2.0` |
| `toml_datetime` | `0.6.3` | `MIT OR Apache-2.0` |
| `toml_edit` | `0.20.2` | `MIT OR Apache-2.0` |
| `tower` | `0.5.2` | `MIT` |
| `tower-http` | `0.6.8` | `MIT` |
| `tower-layer` | `0.3.3` | `MIT` |
| `tower-service` | `0.3.3` | `MIT` |
| `tracing` | `0.1.44` | `MIT` |
| `tracing-attributes` | `0.1.31` | `MIT` |
| `tracing-core` | `0.1.36` | `MIT` |
| `tract-core` | `0.23.4` | `MIT OR Apache-2.0` |
| `tract-data` | `0.23.4` | `MIT OR Apache-2.0` |
| `tract-extra` | `0.23.4` | `MIT OR Apache-2.0` |
| `tract-hir` | `0.23.4` | `MIT OR Apache-2.0` |
| `tract-linalg` | `0.23.4` | `MIT OR Apache-2.0` |
| `tract-nnef` | `0.23.4` | `MIT OR Apache-2.0` |
| `tract-onnx` | `0.23.4` | `MIT OR Apache-2.0` |
| `tract-onnx-opl` | `0.23.4` | `MIT OR Apache-2.0` |
| `tract-pulse` | `0.23.4` | `MIT OR Apache-2.0` |
| `tract-pulse-opl` | `0.23.4` | `MIT OR Apache-2.0` |
| `tract-transformers` | `0.23.4` | `MIT OR Apache-2.0` |
| `transpose` | `0.2.3` | `MIT OR Apache-2.0` |
| `try-lock` | `0.2.5` | `MIT` |
| `ttf-parser` | `0.25.1` | `MIT OR Apache-2.0` |
| `tungstenite` | `0.24.0` | `MIT OR Apache-2.0` |
| `two-face` | `0.5.2+bat-0.26.1` | `MIT OR Apache-2.0` |
| `type1-encoding-parser` | `0.1.1` | `MIT` |
| `typeid` | `1.0.3` | `MIT OR Apache-2.0` |
| `typenum` | `1.20.0` | `MIT OR Apache-2.0` |
| `typespec` | `1.0.0` | `MIT` |
| `typespec_client_core` | `1.0.0` | `MIT` |
| `typespec_macros` | `1.0.0` | `MIT` |
| `ucd-trie` | `0.1.7` | `MIT OR Apache-2.0` |
| `unicase` | `2.9.0` | `MIT OR Apache-2.0` |
| `unicode-bidi` | `0.3.18` | `MIT OR Apache-2.0` |
| `unicode-bidi-mirroring` | `0.4.0` | `MIT/Apache-2.0` |
| `unicode-ccc` | `0.4.0` | `MIT/Apache-2.0` |
| `unicode-general-category` | `1.1.0` | `Apache-2.0` |
| `unicode-ident` | `1.0.22` | `(MIT OR Apache-2.0) AND Unicode-3.0` |
| `unicode-linebreak` | `0.1.5` | `Apache-2.0` |
| `unicode-normalization` | `0.1.25` | `MIT OR Apache-2.0` |
| `unicode-normalization-alignments` | `0.1.12` | `MIT/Apache-2.0` |
| `unicode-properties` | `0.1.4` | `MIT/Apache-2.0` |
| `unicode-script` | `0.5.8` | `MIT OR Apache-2.0` |
| `unicode-segmentation` | `1.12.0` | `MIT OR Apache-2.0` |
| `unicode-truncate` | `1.1.0` | `MIT OR Apache-2.0` |
| `unicode-truncate` | `2.0.1` | `MIT OR Apache-2.0` |
| `unicode-vo` | `0.1.0` | `MIT/Apache-2.0` |
| `unicode-width` | `0.1.14` | `MIT OR Apache-2.0` |
| `unicode-width` | `0.2.0` | `MIT OR Apache-2.0` |
| `unicode_categories` | `0.1.1` | `MIT OR Apache-2.0` |
| `unsafe-libyaml` | `0.2.11` | `MIT` |
| `untrusted` | `0.9.0` | `ISC` |
| `url` | `2.5.9` | `MIT OR Apache-2.0` |
| `urlencoding` | `2.1.3` | `MIT` |
| `usvg` | `0.46.0` | `Apache-2.0 OR MIT` |
| `usvg` | `0.47.0` | `Apache-2.0 OR MIT` |
| `utf-8` | `0.7.6` | `MIT OR Apache-2.0` |
| `utf8_iter` | `1.0.4` | `Apache-2.0 OR MIT` |
| `utf8parse` | `0.2.2` | `Apache-2.0 OR MIT` |
| `uuid` | `1.21.0` | `Apache-2.0 OR MIT` |
| `uuid-simd` | `0.8.0` | `MIT` |
| `vcpkg` | `0.2.15` | `MIT/Apache-2.0` |
| `version_check` | `0.9.5` | `MIT/Apache-2.0` |
| `vsimd` | `0.8.0` | `MIT` |
| `vtparse` | `0.6.2` | `MIT` |
| `wait-timeout` | `0.2.1` | `MIT/Apache-2.0` |
| `walkdir` | `2.5.0` | `Unlicense/MIT` |
| `want` | `0.3.1` | `MIT` |
| `webpki-roots` | `1.0.10` | `CDLA-Permissive-2.0` |
| `weezl` | `0.1.12` | `MIT OR Apache-2.0` |
| `wezterm-bidi` | `0.2.3` | `MIT AND Unicode-DFS-2016` |
| `wezterm-blob-leases` | `0.1.1` | `MIT` |
| `wezterm-color-types` | `0.3.0` | `MIT` |
| `wezterm-dynamic` | `0.2.1` | `MIT` |
| `wezterm-dynamic-derive` | `0.1.1` | `MIT` |
| `wezterm-input-types` | `0.1.0` | `MIT` |
| `wide` | `0.8.3` | `Zlib OR Apache-2.0 OR MIT` |
| `winapi` | `0.3.9` | `MIT/Apache-2.0` |
| `winapi-util` | `0.1.11` | `Unlicense OR MIT` |
| `windows` | `0.54.0` | `MIT OR Apache-2.0` |
| `windows` | `0.58.0` | `MIT OR Apache-2.0` |
| `windows-core` | `0.54.0` | `MIT OR Apache-2.0` |
| `windows-core` | `0.58.0` | `MIT OR Apache-2.0` |
| `windows-implement` | `0.58.0` | `MIT OR Apache-2.0` |
| `windows-interface` | `0.58.0` | `MIT OR Apache-2.0` |
| `windows-link` | `0.2.1` | `MIT OR Apache-2.0` |
| `windows-registry` | `0.6.1` | `MIT OR Apache-2.0` |
| `windows-result` | `0.1.2` | `MIT OR Apache-2.0` |
| `windows-result` | `0.2.0` | `MIT OR Apache-2.0` |
| `windows-result` | `0.4.1` | `MIT OR Apache-2.0` |
| `windows-strings` | `0.1.0` | `MIT OR Apache-2.0` |
| `windows-strings` | `0.5.1` | `MIT OR Apache-2.0` |
| `windows-sys` | `0.48.0` | `MIT OR Apache-2.0` |
| `windows-sys` | `0.59.0` | `MIT OR Apache-2.0` |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` |
| `windows-targets` | `0.48.5` | `MIT OR Apache-2.0` |
| `windows-targets` | `0.52.6` | `MIT OR Apache-2.0` |
| `windows_x86_64_gnullvm` | `0.48.5` | `MIT OR Apache-2.0` |
| `windows_x86_64_gnullvm` | `0.52.6` | `MIT OR Apache-2.0` |
| `winnow` | `0.5.40` | `MIT` |
| `writeable` | `0.6.2` | `Unicode-3.0` |
| `wyz` | `0.5.1` | `MIT` |
| `xmlparser` | `0.13.6` | `MIT/Apache-2.0` |
| `xmlwriter` | `0.1.0` | `MIT` |
| `xterm-color` | `1.0.2` | `MIT OR Apache-2.0` |
| `yansi` | `1.0.1` | `MIT OR Apache-2.0` |
| `yazi` | `0.2.2` | `Apache-2.0 OR MIT` |
| `yoke` | `0.8.1` | `Unicode-3.0` |
| `yoke-derive` | `0.8.1` | `Unicode-3.0` |
| `zeno` | `0.3.3` | `Apache-2.0 OR MIT` |
| `zerocopy` | `0.8.33` | `BSD-2-Clause OR Apache-2.0 OR MIT` |
| `zerocopy-derive` | `0.8.33` | `BSD-2-Clause OR Apache-2.0 OR MIT` |
| `zerofrom` | `0.1.6` | `Unicode-3.0` |
| `zerofrom-derive` | `0.1.6` | `Unicode-3.0` |
| `zeroize` | `1.9.1` | `Apache-2.0 OR MIT` |
| `zerotrie` | `0.2.3` | `Unicode-3.0` |
| `zerovec` | `0.11.5` | `Unicode-3.0` |
| `zerovec-derive` | `0.11.2` | `Unicode-3.0` |
| `zmij` | `1.0.12` | `MIT` |
| `zstd` | `0.14.3` | `BSD-3-Clause` |
| `zstd-safe` | `8.2.0` | `BSD-3-Clause` |
| `zstd-sys` | `2.1.2+zstd.1.5.7` | `BSD-3-Clause` |
| `zune-core` | `0.4.12` | `MIT OR Apache-2.0 OR Zlib` |
| `zune-core` | `0.5.1` | `MIT OR Apache-2.0 OR Zlib` |
| `zune-jpeg` | `0.4.21` | `MIT OR Apache-2.0 OR Zlib` |
| `zune-jpeg` | `0.5.11` | `MIT OR Apache-2.0 OR Zlib` |

</details>
