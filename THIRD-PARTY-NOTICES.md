# Third-party notices

This private development inventory covers both Rust manifests and the installed pnpm workspace, including tools, tests and platform-specific packages. Some components are absent from a given installer. The project licence is [pending](LICENSE-PENDING.md).

## Fonts and data

The interface bundles IBM Plex Sans, Serif, Mono and Sans Arabic from Fontsource 6.0.0. Each family’s [SIL Open Font License 1.1 notice](src/assets/fonts/) accompanies its WOFF2 files.

- [IBM Plex Sans Arabic](src-tauri/assets/fonts/OFL.txt) © 2017 IBM Corp., SIL Open Font License 1.1, reserved name Plex.
- [Liberation Sans](src-tauri/assets/fonts/LICENSE_LIBERATION) includes digitized data © 2010 Google Corporation and © 2012 Red Hat, Inc., SIL Open Font License 1.1. See the linked text for reserved names.
- The public reference snapshots in the fixtures, the Tadawul universe and the Saudi starter archive retain their source terms. Review the bundled GASTAT reuse policy and each source's permissions before distributing data.
- Sample companies are fictional. They are checked against local Tadawul and GLEIF snapshots during sample generation.

## How to refresh this inventory

Use the committed lockfiles. Run `cargo deny check licenses`, `cargo deny list --format json --layout crate` and `cargo metadata --locked --format-version 1` from both `src-tauri` and `xtask`. Run `pnpm licenses list --json` from the repository root after installing the locked dependencies. The groups below retain the licence expressions declared by each package, including alternatives. Cargo metadata also covers dependencies omitted from the filtered graph.

Use the original licence text and copyright notices supplied with each included component for release packaging. Review the outstanding exceptions in the progress ledger before any public distribution.

## Rust dependencies (673 package versions)

### (Apache-2.0 OR MIT) AND BSD-3-Clause

- `encoding_rs@0.8.44`

### (MIT OR Apache-2.0) AND Unicode-3.0

- `unicode-ident@1.0.27`, `unicode-normalization@0.1.26`, `unicode-properties@0.1.5`

### 0BSD OR MIT OR Apache-2.0

- `adler2@2.0.1`

### Apache-2.0

- `allsorts-azul@0.17.4`, `borsh-derive@1.9.0`, `sync_wrapper@1.0.3`, `tao@0.38.0`, `unicode-canonical-combining-class@1.0.0`
- `unicode-general-category@1.1.0`, `unicode-joining-type@1.0.0`, `zopfli@0.8.4`

### Apache-2.0 / MIT

- `fnv@1.0.7`

### Apache-2.0 AND ISC

- `ring@0.17.14`

### Apache-2.0 AND MIT

- `dpi@0.1.2`

### Apache-2.0 OR BSL-1.0

- `ryu@1.0.23`

### Apache-2.0 OR ISC OR MIT

- `hyper-rustls@0.27.11`, `rustls@0.23.49`, `rustls-native-certs@0.8.5`

### Apache-2.0 OR MIT

- `async-channel@2.5.0`, `async-executor@1.14.1`, `async-io@2.7.0`, `async-lock@3.5.0`, `async-process@2.6.0`
- `async-signal@0.2.15`, `async-task@4.8.0`, `atomic-waker@1.1.2`, `autocfg@1.5.2`, `bit-set@0.11.1`
- `bit-vec@0.10.2`, `blocking@1.7.0`, `cargo_toml@1.0.1`, `codepage@0.1.3`, `color@0.3.3`
- `concurrent-queue@2.5.0`, `const-oid@0.10.3`, `ctor@1.0.15`, `equivalent@1.0.3`, `event-listener@5.4.2`
- `event-listener-strategy@0.5.4`, `fastrand@2.5.0`, `fearless_simd@0.4.1`, `fearless_simd@1.4.0`, `futures-lite@2.7.0`
- `glifo@0.1.1`, `hayro@0.7.1`, `hayro-ccitt@0.3.0`, `hayro-ccitt@0.4.0`, `hayro-cmap@0.1.2`
- `hayro-interpret@0.7.0`, `hayro-jbig2@0.3.1`, `hayro-jpeg2000@0.3.5`, `hayro-postscript@0.2.0`, `hayro-syntax@0.7.2`
- `idna_adapter@1.2.2`, `indexmap@1.9.3`, `indexmap@2.15.0`, `kurbo@0.13.2`, `libappindicator@0.10.0`
- `libappindicator-sys@0.10.0`, `linebender_resource_handle@0.1.1`, `link-section@0.19.5`, `muda@0.22.3`, `multiversion_no_op@1.0.0`
- `parking@2.2.1`, `peniko@0.6.1`, `pin-project-lite@0.2.19`, `polling@3.12.0`, `rustc-hash@2.1.5`
- `simd_cesu8@1.2.1`, `tauri@2.13.1`, `tauri-build@2.8.1`, `tauri-codegen@2.8.1`, `tauri-macros@2.8.1`
- `tauri-plugin@2.8.1`, `tauri-plugin-dialog@2.9.0`, `tauri-plugin-fs@2.8.0`, `tauri-plugin-notification@2.8.1`, `tauri-plugin-opener@2.7.3`
- `tauri-plugin-single-instance@2.5.5`, `tauri-plugin-window-state@2.5.1`, `tauri-runtime@2.13.1`, `tauri-runtime-wry@2.14.0`, `tauri-utils@2.11.1`
- `utf8_iter@1.1.0`, `utf_types@1.0.0`, `uuid@1.30.0`, `vello_common@0.0.8`, `vello_common@0.0.9`
- `vello_cpu@0.0.8`, `window-vibrancy@0.8.1`, `wry@0.58.2`, `zeroize@1.9.2`

### Apache-2.0 WITH LLVM-exception

- `target-lexicon@0.13.5`

### Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT

- `linux-raw-sys@0.12.1`, `rustix@1.1.7`, `wasi@0.11.1+wasi-snapshot-preview1`, `wasip2@1.0.4+wasi-0.2.12`, `wit-bindgen@0.57.1`

### Apache-2.0/MIT

- `cesu8@1.1.0`, `dbus@0.9.12`, `gl-context-loader@0.1.10`, `hyphenation@0.8.4`, `hyphenation_commons@0.8.4`
- `libdbus-sys@0.2.7`

### BSD-2-Clause OR Apache-2.0 OR MIT

- `zerocopy@0.8.66`, `zerocopy-derive@0.8.66`

### BSD-3-Clause

- `alloc-no-stdlib@2.0.4`, `alloc-no-stdlib@3.0.0`, `alloc-stdlib@0.2.4`, `alloc-stdlib@0.3.0`, `glyph-names@0.2.0`
- `sha1_smol@1.0.1`, `subtle@2.6.1`

### BSD-3-Clause AND MIT

- `brotli@8.0.4`, `brotli@9.1.6`

### BSD-3-Clause OR Apache-2.0

- `moxcms@0.8.2`, `pic-scale@0.7.18`, `pxfm@0.2.4`

### BSD-3-Clause OR MIT OR Apache-2.0

- `num_enum@0.7.6`, `num_enum_derive@0.7.6`

### BSD-3-Clause/MIT

- `brotli-decompressor@5.0.3`, `brotli-decompressor@6.4.2`

### CC0-1.0 OR MIT-0 OR Apache-2.0

- `dunce@1.0.5`

### CDLA-Permissive-2.0

- `webpki-root-certs@1.0.12`

### ISC

- `libloading@0.9.1`, `rustls-webpki@0.103.17`, `untrusted@0.9.0`

### ISC AND (Apache-2.0 OR ISC)

- `aws-lc-rs@1.20.0`

### ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)

- `aws-lc-sys@0.48.0`

### MIT

- `aliasable@0.1.3`, `atk@0.19.0`, `atk-sys@0.19.0`, `azul-core@0.0.13`, `azul-css@0.0.13`
- `azul-layout@0.0.13`, `bincode@1.3.3`, `block2@0.6.2`, `bytes@1.12.2`, `cairo-rs@0.22.11`
- `cairo-sys-rs@0.22.9`, `calamine@0.36.1`, `cargo_metadata@0.23.1`, `cfb@0.14.0`, `cfg_aliases@0.2.2`
- `color_quant@1.1.0`, `combine@4.6.10`, `core_maths@0.1.1`, `crunchy@0.2.4`, `darling@0.24.1`
- `darling_core@0.24.1`, `darling_macro@0.24.1`, `derive_more@2.1.1`, `derive_more-impl@2.1.1`, `dlopen2@0.8.2`
- `dlopen2_derive@0.4.3`, `docx-rs@0.4.22`, `dom_query@0.30.1`, `embed-resource@3.0.12`, `endi@1.1.1`
- `fax@0.2.7`, `gdk@0.19.0`, `gdk-pixbuf@0.22.11`, `gdk-pixbuf-sys@0.22.9`, `gdk-sys@0.19.0`
- `gdkwayland-sys@0.19.0`, `gdkx11@0.19.0`, `gdkx11-sys@0.19.0`, `generic-array@0.14.7`, `gio@0.22.11`
- `gio-sys@0.22.11`, `glib@0.22.11`, `glib-macros@0.22.11`, `glib-sys@0.22.11`, `gobject-sys@0.22.9`
- `grid@1.0.1`, `gtk@0.19.0`, `gtk-sys@0.19.0`, `gtk3-macros@0.19.0`, `http-body@1.1.0`
- `http-body-util@0.1.5`, `hyper@1.13.1`, `hyper-util@0.1.22`, `ico@0.6.0`, `infer@0.22.0`
- `is-docker@0.2.0`, `is-wsl@0.4.0`, `javascriptcore-rs@2.1.0`, `javascriptcore-rs-sys@2.1.0`, `libm@0.2.16`
- `libredox@0.1.25`, `libsqlite3-sys@0.38.2`, `lopdf@0.44.0`, `lru@0.16.4`, `memoffset@0.9.1`
- `mio@1.2.6`, `new_debug_unreachable@1.0.6`, `nom@8.0.0`, `objc2@0.6.5`, `objc2-encode@4.1.0`
- `objc2-foundation@0.3.2`, `open@5.4.5`, `pango@0.22.9`, `pango-sys@0.22.11`, `phf@0.13.1`
- `phf@0.14.0`, `phf_codegen@0.14.0`, `phf_generator@0.13.1`, `phf_generator@0.14.0`, `phf_macros@0.13.1`
- `phf_macros@0.14.0`, `phf_shared@0.13.1`, `phf_shared@0.14.0`, `plist@1.11.0`, `pocket-resources@0.3.2`
- `precomputed-hash@0.1.1`, `printpdf@0.12.5`, `quick-xml@0.41.0`, `quick-xml@0.42.0`, `redox_syscall@0.5.18`
- `redox_users@0.5.3`, `rfd@0.18.0`, `rsqlite-vfs@0.1.1`, `rusqlite@0.40.2`, `rust-fontconfig@4.4.11`
- `rust_decimal@1.43.0`, `rustybuzz@0.20.1`, `schannel@0.1.31`, `schemars@0.8.22`, `schemars@1.2.3`
- `schemars_derive@0.8.22`, `schemars_derive@1.2.3`, `simd-adler32@0.3.10`, `slab@0.4.12`, `soup3@0.9.0`
- `soup3-sys@0.9.0`, `sqlite-wasm-rs@0.5.5`, `strsim@0.11.1`, `synstructure@0.14.0`, `taffy@0.10.1`
- `tauri-winres@0.3.7`, `tiff@0.11.3`, `tokio@1.55.0`, `tokio-macros@2.7.2`, `tokio-util@0.7.20`
- `tower@0.5.3`, `tower-http@0.6.11`, `tower-layer@0.3.3`, `tower-service@0.3.3`, `tracing@0.1.45`
- `tracing-attributes@0.1.32`, `tracing-core@0.1.37`, `try-lock@0.2.5`, `ts-rs@12.0.1`, `ts-rs-macros@12.0.1`
- `uds_windows@1.2.1`, `urlpattern@0.6.0`, `version-compare@0.2.2`, `vswhom@0.1.0`, `vswhom-sys@0.1.3`
- `want@0.3.2`, `webkit2gtk@3.1.0`, `webkit2gtk-sys@3.1.0`, `webview2-com@0.39.1`, `webview2-com-macros@0.8.1`
- `webview2-com-sys@0.39.1`, `winnow@1.0.5`, `winreg@0.56.0`, `x11@2.21.0`, `x11-dl@2.21.0`
- `xmlwriter@0.1.0`, `zbus@5.19.0`, `zbus@6.8.0`, `zbus_macros@5.19.0`, `zbus_macros@6.8.0`
- `zbus_names@4.3.5`, `zbus_utils@6.2.0`, `zcheapstr@1.4.0`, `zip@4.6.1`, `zip@7.4.0`
- `zip@8.6.0`, `zmij@1.0.23`, `zocket@0.2.1`, `zruntime@0.2.5`, `zvariant@5.15.1`
- `zvariant_derive@5.15.1`, `zvariant_utils@4.2.0`

### MIT OR Apache-2.0

- `aes@0.9.4`, `android_system_properties@0.1.7`, `anyhow@1.0.105`, `arbitrary@1.5.0`, `arrayvec@0.7.9`
- `async-broadcast@0.7.2`, `async-recursion@1.2.0`, `async-trait@0.1.92`, `atoi_simd@0.18.1`, `base64@0.21.7`
- `base64@0.22.1`, `base64@0.23.1`, `bitflags@2.13.2`, `block-buffer@0.10.4`, `block-buffer@0.12.3`
- `block-padding@0.4.2`, `borsh@1.9.0`, `bumpalo@3.20.4`, `camino@1.2.6`, `cargo-platform@0.3.5`
- `cbc@0.2.1`, `cc@1.16.0`, `cfg-expr@0.20.11`, `cfg-if@1.0.5`, `chacha20@0.10.2`
- `chrono@0.4.46`, `cipher@0.5.3`, `cmake@0.1.58`, `cookie@0.18.4`, `core-foundation@0.10.1`
- `core-foundation-sys@0.8.7`, `core-graphics@0.25.0`, `core-graphics-types@0.2.0`, `cpubits@0.1.1`, `cpufeatures@0.2.17`
- `cpufeatures@0.3.2`, `crc32fast@1.5.6`, `crossbeam-channel@0.5.17`, `crossbeam-utils@0.8.23`, `crypto-common@0.1.7`
- `crypto-common@0.2.2`, `debug_unsafe@0.1.4`, `deranged@0.5.9`, `derive_arbitrary@1.5.0`, `diff@0.1.13`
- `digest@0.10.7`, `digest@0.11.3`, `dirs@7.0.0`, `dirs-sys@0.5.0`, `displaydoc@0.2.7`
- `dtoa@1.0.11`, `dyn-clone@1.0.20`, `ecb@0.2.1`, `embed_plist@1.2.2`, `enumflags2@0.7.12`
- `enumflags2_derive@0.7.12`, `erased-serde@0.4.12`, `errno@0.3.15`, `euclid@0.22.14`, `fast-float2@0.2.4`
- `fdeflate@0.3.7`, `field-offset@0.3.7`, `find-msvc-tools@0.1.18`, `fixedbitset@0.5.9`, `flate2@1.1.11`
- `font-types@0.11.3`, `form_urlencoded@1.2.3`, `futures-channel@0.3.34`, `futures-core@0.3.34`, `futures-executor@0.3.34`
- `futures-io@0.3.34`, `futures-macro@0.3.34`, `futures-sink@0.3.34`, `futures-task@0.3.34`, `futures-util@0.3.34`
- `getrandom@0.2.17`, `getrandom@0.3.4`, `getrandom@0.4.4`, `gif@0.14.2`, `glob@0.3.4`
- `half@2.7.1`, `hashbrown@0.12.3`, `hashbrown@0.15.5`, `hashbrown@0.16.1`, `hashbrown@0.17.2`
- `hashlink@0.12.3`, `heck@0.4.1`, `heck@0.5.0`, `hermit-abi@0.5.3`, `hex@0.4.3`
- `html5ever@0.40.1`, `http@1.6.0`, `httparse@1.10.1`, `httpdate@1.0.4`, `hybrid-array@0.4.16`
- `hypher@0.1.8`, `iana-time-zone@0.1.65`, `iana-time-zone-haiku@0.1.2`, `idna@1.1.0`, `image@0.25.10`
- `inout@0.2.6`, `ipnet@2.12.3`, `itoa@1.0.19`, `jni@0.22.5`, `jni-macros@0.22.5`
- `jni-sys@0.3.1`, `jni-sys@0.4.1`, `jni-sys-macros@0.4.1`, `jobserver@0.1.36`, `js-sys@0.3.108`
- `jsonptr@0.8.2`, `keyboard-types@0.8.3`, `libc@0.2.192`, `lock_api@0.4.14`, `log@0.4.35`
- `markup5ever@0.40.0`, `md-5@0.11.0`, `mime@0.3.18`, `ndk@0.9.0`, `ndk-context@0.1.1`
- `ndk-sys@0.6.0+11769913`, `notify-rust@4.19.1`, `num-conv@0.2.2`, `num-traits@0.2.19`, `once_cell@1.21.4`
- `openssl-probe@0.2.2`, `ordered-stream@0.2.1`, `ouroboros@0.18.5`, `ouroboros_macro@0.18.5`, `parking_lot@0.12.5`
- `parking_lot_core@0.9.12`, `pathfinder_simd@0.5.7`, `percent-encoding@2.3.2`, `petgraph@0.8.3`, `piper@0.2.5`
- `pkg-config@0.3.34`, `png@0.18.1`, `polycool@0.4.0`, `powerfmt@0.2.1`, `ppv-lite86@0.2.21`
- `pretty_assertions@1.4.1`, `proc-macro-crate@3.5.0`, `proc-macro2@1.0.107`, `quinn@0.11.12`, `quinn-proto@0.11.19`
- `quinn-udp@0.5.16`, `quote@1.0.47`, `rand@0.10.5`, `rand@0.8.8`, `rand@0.9.5`
- `rand_chacha@0.3.1`, `rand_chacha@0.9.0`, `rand_core@0.10.1`, `rand_core@0.6.4`, `rand_core@0.9.5`
- `rand_pcg@0.10.3`, `read-fonts@0.39.2`, `ref-cast@1.0.27`, `ref-cast-impl@1.0.27`, `regex@1.13.2`
- `regex-automata@0.4.19`, `regex-syntax@0.8.12`, `reqwest@0.13.5`, `roxmltree@0.21.3`, `rust_xlsxwriter@0.96.0`
- `rustc_version@0.4.1`, `rustls-pki-types@1.16.0`, `rustls-platform-verifier@0.7.1`, `rustls-platform-verifier-android@0.2.0`, `rustversion@1.0.23`
- `scopeguard@1.2.0`, `security-framework@3.7.0`, `security-framework-sys@2.17.0`, `semver@1.0.28`, `serde@1.0.230`
- `serde-untagged@0.1.9`, `serde_core@1.0.230`, `serde_derive@1.0.230`, `serde_derive_internals@0.29.1`, `serde_derive_internals@0.30.0`
- `serde_json@1.0.157`, `serde_repr@0.1.21`, `serde_spanned@1.1.3`, `serde_with@3.25.0`, `serde_with_macros@3.25.0`
- `serialize-to-javascript@0.1.2`, `serialize-to-javascript-impl@0.1.2`, `servo_arc@0.5.0`, `sha2@0.10.9`, `sha2@0.11.3`
- `shlex@2.0.1`, `signal-hook-registry@1.4.9`, `simdutf8@0.1.5`, `siphasher@1.0.6`, `skrifa@0.42.1`
- `smallvec@1.16.7`, `socket2@0.6.7`, `stable_deref_trait@1.2.1`, `static_assertions@1.1.0`, `string_cache@0.11.0`
- `string_cache_codegen@0.11.2`, `subsetter@0.2.6`, `swift-rs@1.0.9`, `syn@2.0.119`, `syn@3.0.10`
- `system-deps@7.0.8`, `system-deps@9.0.1`, `tao-macros@0.1.4`, `tauri-winrt-notification@0.8.1`, `tempfile@3.27.0`
- `tendril@0.5.1`, `thiserror@1.0.69`, `thiserror@2.0.24`, `thiserror-impl@1.0.69`, `thiserror-impl@2.0.24`
- `time@0.3.55`, `time-core@0.1.9`, `time-macros@0.2.32`, `tokio-rustls@0.26.6`, `toml@1.2.3+spec-1.1.0`
- `toml_datetime@1.1.3+spec-1.1.0`, `toml_edit@0.25.22+spec-1.1.0`, `toml_parser@1.1.7+spec-1.1.0`, `toml_writer@1.2.0+spec-1.1.0`, `tray-icon@0.27.0`
- `ttf-parser@0.25.1`, `typed-path@0.12.4`, `typeid@1.0.3`, `typenum@1.20.1`, `ucd-trie@0.1.8`
- `unicode-bidi@0.3.18`, `unicode-script@0.5.9`, `unicode-segmentation@1.14.0`, `url@2.5.9`, `wasm-bindgen@0.2.131`
- `wasm-bindgen-futures@0.4.81`, `wasm-bindgen-macro@0.2.131`, `wasm-bindgen-macro-support@0.2.131`, `wasm-bindgen-shared@0.2.131`, `wasm-streams@0.5.0`
- `web-sys@0.3.108`, `web-time@1.1.0`, `web_atoms@0.3.0`, `weezl@0.1.12`, `weezl@0.2.1`
- `windows@0.61.3`, `windows@0.62.2`, `windows-collections@0.2.0`, `windows-collections@0.3.2`, `windows-core@0.61.2`
- `windows-core@0.62.2`, `windows-future@0.2.1`, `windows-future@0.3.2`, `windows-implement@0.60.2`, `windows-interface@0.59.3`
- `windows-link@0.1.3`, `windows-link@0.100.0`, `windows-link@0.101.0`, `windows-link@0.2.1`, `windows-numerics@0.2.0`
- `windows-numerics@0.3.1`, `windows-result@0.3.4`, `windows-result@0.4.1`, `windows-strings@0.4.2`, `windows-strings@0.5.1`
- `windows-sys@0.101.0`, `windows-sys@0.45.0`, `windows-sys@0.52.0`, `windows-sys@0.61.2`, `windows-targets@0.42.2`
- `windows-targets@0.52.6`, `windows-threading@0.1.0`, `windows-threading@0.2.1`, `windows-version@0.1.7`, `windows_aarch64_gnullvm@0.42.2`
- `windows_aarch64_gnullvm@0.52.6`, `windows_aarch64_msvc@0.42.2`, `windows_aarch64_msvc@0.52.6`, `windows_i686_gnu@0.42.2`, `windows_i686_gnu@0.52.6`
- `windows_i686_gnullvm@0.52.6`, `windows_i686_msvc@0.42.2`, `windows_i686_msvc@0.52.6`, `windows_x86_64_gnu@0.42.2`, `windows_x86_64_gnu@0.52.6`
- `windows_x86_64_gnullvm@0.42.2`, `windows_x86_64_gnullvm@0.52.6`, `windows_x86_64_msvc@0.42.2`, `windows_x86_64_msvc@0.52.6`, `write-fonts@0.48.1`
- `yansi@1.0.1`

### MIT OR Apache-2.0 OR LGPL-2.1-or-later

- `r-efi@5.3.0`, `r-efi@7.2.0`

### MIT OR Apache-2.0 OR Zlib

- `lru-slab@0.1.3`, `raw-window-handle@0.6.2`, `static_vcruntime@3.0.0`, `zune-core@0.5.6`, `zune-jpeg@0.5.19`

### MIT OR Zlib OR Apache-2.0

- `miniz_oxide@0.8.9`, `miniz_oxide@0.9.1`

### MIT/Apache-2.0

- `core_detect@1.0.0`, `fallible-iterator@0.3.0`, `fallible-streaming-iterator@0.1.9`, `foreign-types@0.5.0`, `foreign-types-macros@0.2.4`
- `foreign-types-shared@0.3.1`, `guillotiere@0.7.0`, `ident_case@1.0.1`, `jni@0.21.1`, `json-patch@5.0.0`
- `mac-notification-sys@0.6.16`, `mmapio@0.9.1`, `pathfinder_geometry@0.5.1`, `proc-macro2-diagnostics@0.10.1`, `quick-error@2.0.1`
- `rangemap@1.10.0`, `serde_urlencoded@0.7.1`, `sqlite-vec@0.1.7-alpha.10`, `stringprep@0.1.5`, `unicode-bidi-mirroring@0.4.0`
- `unicode-ccc@0.4.0`, `vcpkg@0.2.15`, `version_check@0.9.5`, `winapi@0.3.9`, `winapi-i686-pc-windows-gnu@0.4.0`
- `winapi-x86_64-pc-windows-gnu@0.4.0`, `xmlparser@0.13.6`

### MPL-2.0

- `azul-simplecss@0.2.3`, `cssparser@0.38.0`, `cssparser-macros@0.7.1`, `dtoa-short@0.3.5`, `option-ext@0.2.0`
- `selectors@0.41.0`

### Unicode-3.0

- `icu_collections@2.4.0`, `icu_locale_core@2.4.0`, `icu_normalizer@2.4.0`, `icu_normalizer_data@2.4.0`, `icu_properties@2.4.0`
- `icu_properties_data@2.4.0`, `icu_provider@2.4.0`, `litemap@0.8.3`, `potential_utf@0.1.6`, `tinystr@0.8.5`
- `writeable@0.6.4`, `yoke@0.8.4`, `yoke-derive@0.8.4`, `zerofrom@0.1.8`, `zerofrom-derive@0.1.8`
- `zerotrie@0.2.5`, `zerovec@0.11.9`, `zerovec-derive@0.11.7`

### Unlicense OR MIT

- `aho-corasick@1.1.5`, `byteorder@1.5.1`, `byteorder-lite@0.1.0`, `memchr@2.8.4`, `termcolor@1.4.1`
- `winapi-util@0.1.11`

### Unlicense/MIT

- `csv@1.4.0`, `csv-core@0.1.13`, `fst@0.4.7`, `same-file@1.0.6`, `walkdir@2.5.1`

### Zlib

- `foldhash@0.1.5`, `foldhash@0.2.0`, `slotmap@1.1.1`, `zlib-rs@0.6.10`

### Zlib OR Apache-2.0 OR MIT

- `bytemuck@1.25.2`, `bytemuck_derive@1.12.1`, `dispatch2@0.3.1`, `objc2-app-kit@0.3.2`, `objc2-cloud-kit@0.3.2`
- `objc2-core-data@0.3.2`, `objc2-core-foundation@0.3.2`, `objc2-core-graphics@0.3.2`, `objc2-core-image@0.3.2`, `objc2-core-location@0.3.2`
- `objc2-core-text@0.3.2`, `objc2-exception-helper@0.1.1`, `objc2-io-surface@0.3.2`, `objc2-quartz-core@0.3.2`, `objc2-ui-kit@0.3.2`
- `objc2-uniform-type-identifiers@0.3.2`, `objc2-user-notifications@0.3.2`, `objc2-web-kit@0.3.2`, `tinyvec@1.13.3`

## JavaScript dependencies (392 package versions)

### 0BSD

- `tslib@2.9.1`

### Apache-2.0

- `@typescript/typescript-win32-x64@7.0.2`, `aria-query@5.3.0`, `aria-query@5.3.2`, `baseline-browser-mapping@2.11.46`, `detect-libc@2.1.2`
- `doctrine@3.0.0`, `expect-type@1.4.0`, `pdfjs-dist@6.2.108`, `typescript@7.0.2`, `xml-name-validator@5.0.0`

### Apache-2.0 OR MIT

- `@tauri-apps/api@2.13.0`, `@tauri-apps/cli@2.13.1`, `@tauri-apps/cli-win32-x64-msvc@2.13.1`

### BSD-2-Clause

- `entities@9.0.0`, `esprima@4.0.1`, `esutils@2.0.3`, `webidl-conversions@8.0.1`

### BSD-3-Clause

- `d3-ease@3.0.2`, `source-map@0.6.1`, `source-map-js@1.3.0`, `tough-cookie@6.1.1`

### BlueOak-1.0.0

- `glob@13.0.7`, `graceful-fs@4.2.12`, `lru-cache@11.6.6`, `minimatch@10.2.6`, `minipass@7.1.3`
- `path-scurry@2.0.2`

### CC-BY-4.0

- `caniuse-lite@1.0.30001835`

### CC0-1.0

- `mdn-data@2.27.1`

### ISC

- `@ungap/structured-clone@1.4.1`, `d3-array@3.2.5`, `d3-color@3.1.1`, `d3-format@3.1.3`, `d3-interpolate@3.0.2`
- `d3-path@3.1.1`, `d3-scale@4.0.3`, `d3-shape@3.2.1`, `d3-time@3.1.1`, `d3-time-format@4.1.1`
- `d3-timer@3.0.2`, `electron-to-chromium@1.5.515`, `internmap@2.0.3`, `lru-cache@5.1.1`, `lucide-react@1.28.0`
- `picocolors@1.1.1`, `saxes@6.0.0`, `semver@6.3.2`, `semver@7.8.6`, `siginfo@2.0.0`
- `yallist@3.1.1`

### MIT

- `@adobe/css-tools@4.5.0`, `@asamuzakjp/css-color@5.1.11`, `@asamuzakjp/dom-selector@7.1.1`, `@asamuzakjp/generational-cache@1.0.1`, `@asamuzakjp/nwsapi@2.3.9`
- `@babel/code-frame@7.29.20`, `@babel/compat-data@7.29.17`, `@babel/core@7.29.21`, `@babel/generator@7.29.21`, `@babel/helper-compilation-targets@7.29.17`
- `@babel/helper-globals@7.29.17`, `@babel/helper-module-imports@7.29.17`, `@babel/helper-module-transforms@7.29.20`, `@babel/helper-string-parser@7.29.20`, `@babel/helper-validator-identifier@7.29.20`
- `@babel/helper-validator-option@7.29.17`, `@babel/helpers@7.29.20`, `@babel/parser@7.29.21`, `@babel/runtime@7.29.20`, `@babel/template@7.29.17`
- `@babel/traverse@7.29.20`, `@babel/types@7.29.20`, `@bramus/specificity@2.4.7`, `@csstools/css-calc@3.4.4`, `@csstools/css-color-parser@4.2.8`
- `@csstools/css-parser-algorithms@4.0.3`, `@csstools/css-tokenizer@4.0.3`, `@esbuild/win32-x64@0.28.2`, `@exodus/bytes@1.16.0`, `@joshwooding/vite-plugin-react-docgen-typescript@0.7.0`
- `@jridgewell/gen-mapping@0.3.13`, `@jridgewell/remapping@2.3.5`, `@jridgewell/resolve-uri@3.1.3`, `@jridgewell/sourcemap-codec@1.6.0`, `@jridgewell/trace-mapping@0.3.31`
- `@napi-rs/canvas@1.2.1`, `@napi-rs/canvas-win32-x64-msvc@1.2.1`, `@oxc-parser/binding-win32-x64-msvc@0.127.0`, `@oxc-project/types@0.127.0`, `@oxc-project/types@0.156.0`
- `@oxc-resolver/binding-win32-x64-msvc@11.21.2`, `@reduxjs/toolkit@2.17.0`, `@rolldown/binding-win32-x64-msvc@1.2.19`, `@rolldown/pluginutils@1.1.2`, `@rollup/pluginutils@5.6.1`
- `@standard-schema/spec@1.1.0`, `@standard-schema/utils@0.3.0`, `@storybook/addon-a11y@10.6.11`, `@storybook/builder-vite@10.6.11`, `@storybook/global@5.0.0`
- `@storybook/icons@2.2.0`, `@storybook/react@10.6.11`, `@storybook/react-dom-shim@10.6.11`, `@storybook/react-vite@10.6.11`, `@tailwindcss/node@4.3.3`
- `@tailwindcss/oxide@4.3.3`, `@tailwindcss/oxide-win32-x64-msvc@4.3.3`, `@tailwindcss/vite@4.3.3`, `@testing-library/dom@10.4.2`, `@testing-library/jest-dom@6.9.1`
- `@testing-library/react@16.3.2`, `@testing-library/user-event@14.6.15`, `@types/aria-query@5.0.4`, `@types/babel__core@7.20.5`, `@types/babel__generator@7.27.1`
- `@types/babel__template@7.4.4`, `@types/babel__traverse@7.28.0`, `@types/chai@5.2.3`, `@types/convert-source-map@2.0.3`, `@types/d3-array@3.2.2`
- `@types/d3-color@3.1.3`, `@types/d3-ease@3.0.2`, `@types/d3-interpolate@3.0.4`, `@types/d3-path@3.1.1`, `@types/d3-scale@4.0.9`
- `@types/d3-shape@3.2.0`, `@types/d3-time@3.0.4`, `@types/d3-timer@3.0.2`, `@types/debug@4.1.13`, `@types/deep-eql@4.0.2`
- `@types/doctrine@0.0.9`, `@types/estree@1.0.11`, `@types/estree-jsx@1.0.5`, `@types/hast@3.0.5`, `@types/mdast@4.0.4`
- `@types/ms@2.1.0`, `@types/node@24.10.1`, `@types/react@19.2.7`, `@types/react-dom@19.2.3`, `@types/resolve@1.20.6`
- `@types/unist@2.0.11`, `@types/unist@3.0.3`, `@vitejs/plugin-react@6.0.5`, `@vitest/expect@3.2.4`, `@vitest/expect@4.1.10`
- `@vitest/mocker@4.1.10`, `@vitest/pretty-format@3.2.4`, `@vitest/pretty-format@4.1.10`, `@vitest/runner@4.1.10`, `@vitest/snapshot@4.1.10`
- `@vitest/spy@3.2.4`, `@vitest/spy@4.1.10`, `@vitest/utils@3.2.4`, `@vitest/utils@4.1.10`, `@webcontainer/env@1.1.1`
- `ansi-regex@5.0.1`, `ansi-styles@5.2.0`, `assertion-error@2.0.1`, `ast-types@0.16.3`, `bail@2.0.2`
- `balanced-match@4.0.4`, `bidi-js@1.1.0`, `brace-expansion@5.1.6`, `browserslist@4.30.0`, `bundle-name@4.1.1`
- `ccount@2.0.1`, `chai@5.3.3`, `chai@6.3.0`, `character-entities@2.0.2`, `character-entities-html4@2.1.0`
- `character-entities-legacy@3.0.0`, `character-reference-invalid@2.0.1`, `check-error@2.1.3`, `clsx@2.1.1`, `comma-separated-tokens@2.0.3`
- `convert-source-map@2.0.0`, `css-tree@3.2.1`, `css.escape@1.5.1`, `csstype@3.2.4`, `data-urls@7.0.0`
- `debug@4.4.3`, `decimal.js@10.6.0`, `decimal.js-light@2.5.1`, `decode-named-character-reference@1.3.0`, `deep-eql@5.0.2`
- `default-browser@5.5.1`, `default-browser-id@5.0.1`, `define-lazy-prop@3.0.0`, `dequal@2.0.3`, `devlop@1.1.0`
- `dom-accessibility-api@0.5.16`, `dom-accessibility-api@0.6.3`, `empathic@2.1.0`, `enhanced-resolve@5.27.3`, `es-errors@1.3.0`
- `es-module-lexer@2.3.2`, `es-toolkit@1.54.0`, `esbuild@0.28.2`, `escalade@3.2.0`, `escape-string-regexp@5.0.0`
- `estree-util-is-identifier-name@3.0.0`, `estree-walker@2.0.2`, `estree-walker@3.0.3`, `eventemitter3@5.0.4`, `extend@3.0.2`
- `fdir@6.5.0`, `function-bind@1.1.2`, `gensync@1.0.0-beta.2`, `hasown@2.0.4`, `hast-util-sanitize@5.0.2`
- `hast-util-to-jsx-runtime@2.3.7`, `hast-util-whitespace@3.0.0`, `html-encoding-sniffer@6.0.0`, `html-url-attributes@3.0.1`, `immer@11.2.26`
- `indent-string@4.0.0`, `inline-style-parser@0.2.10`, `is-alphabetical@2.0.1`, `is-alphanumerical@2.0.1`, `is-core-module@2.19.0`
- `is-decimal@2.0.1`, `is-docker@3.0.0`, `is-hexadecimal@2.0.1`, `is-inside-container@1.0.0`, `is-plain-obj@4.1.0`
- `is-potential-custom-element-name@1.0.1`, `is-wsl@3.1.1`, `jiti@2.7.0`, `js-tokens@4.0.0`, `jsdom@29.0.2`
- `jsesc@3.1.0`, `json5@2.2.3`, `jsonc-parser@3.3.1`, `longest-streak@3.1.0`, `loupe@3.2.1`
- `lz-string@1.5.0`, `magic-string@0.30.21`, `magic-string@1.5.3`, `markdown-table@3.1.0`, `mdast-util-find-and-replace@3.0.5`
- `mdast-util-from-markdown@2.1.0`, `mdast-util-gfm@3.1.0`, `mdast-util-gfm-autolink-literal@2.1.2`, `mdast-util-gfm-footnote@2.1.0`, `mdast-util-gfm-strikethrough@2.0.1`
- `mdast-util-gfm-table@2.0.1`, `mdast-util-gfm-task-list-item@2.0.1`, `mdast-util-mdx-expression@2.0.1`, `mdast-util-mdx-jsx@3.2.2`, `mdast-util-mdxjs-esm@2.0.1`
- `mdast-util-phrasing@4.1.0`, `mdast-util-to-hast@13.2.2`, `mdast-util-to-markdown@2.2.6`, `mdast-util-to-string@4.0.0`, `micromark@4.0.3`
- `micromark-core-commonmark@2.0.4`, `micromark-extension-gfm@3.0.0`, `micromark-extension-gfm-autolink-literal@2.1.0`, `micromark-extension-gfm-footnote@2.1.0`, `micromark-extension-gfm-strikethrough@2.1.0`
- `micromark-extension-gfm-table@2.1.2`, `micromark-extension-gfm-tagfilter@2.0.0`, `micromark-extension-gfm-task-list-item@2.1.0`, `micromark-factory-destination@2.0.1`, `micromark-factory-label@2.0.1`
- `micromark-factory-space@2.1.0`, `micromark-factory-title@2.0.1`, `micromark-factory-whitespace@2.0.1`, `micromark-util-character@2.1.1`, `micromark-util-chunked@2.0.1`
- `micromark-util-classify-character@2.0.1`, `micromark-util-combine-extensions@2.0.1`, `micromark-util-decode-numeric-character-reference@2.0.2`, `micromark-util-decode-string@2.0.1`, `micromark-util-edit-map@1.0.0`
- `micromark-util-encode@2.0.1`, `micromark-util-html-tag-name@2.0.1`, `micromark-util-normalize-identifier@2.0.1`, `micromark-util-resolve-all@2.0.1`, `micromark-util-sanitize-uri@2.0.1`
- `micromark-util-subtokenize@2.1.0`, `micromark-util-symbol@2.0.1`, `micromark-util-types@2.0.3`, `min-indent@1.0.1`, `minimist@1.2.8`
- `ms@2.1.3`, `nanoid@3.3.20`, `node-releases@2.0.71`, `obug@2.2.1`, `open@10.2.0`
- `oxc-parser@0.127.0`, `oxc-resolver@11.21.2`, `parse-entities@4.0.2`, `parse5@8.1.1`, `path-parse@1.0.7`
- `pathe@2.0.3`, `pathval@2.0.1`, `picomatch@4.0.7`, `postcss@8.5.35`, `pretty-format@27.5.1`
- `property-information@7.2.0`, `punycode@2.3.1`, `react@19.2.8`, `react-docgen@8.0.5`, `react-docgen-typescript@2.4.0`
- `react-dom@19.2.8`, `react-is@19.2.8`, `react-markdown@10.1.0`, `react-redux@9.3.3`, `react-resizable-panels@4.12.2`
- `recast@0.23.21`, `recharts@3.10.1`, `redent@3.0.0`, `redux@5.0.1`, `redux-thunk@3.1.0`
- `rehype-sanitize@6.0.0`, `remark-gfm@4.0.1`, `remark-parse@11.0.0`, `remark-rehype@11.1.2`, `remark-stringify@11.0.0`
- `require-from-string@2.0.2`, `reselect@5.2.0`, `reselect@5.4.0`, `resolve@1.22.14`, `rolldown@1.2.19`
- `run-applescript@7.1.0`, `scheduler@0.27.0`, `space-separated-tokens@2.0.2`, `stackback@0.0.2`, `std-env@4.3.0`
- `storybook@10.6.11`, `stringify-entities@4.0.5`, `strip-bom@3.0.0`, `strip-indent@3.0.0`, `strip-indent@4.1.1`
- `style-to-object@2.0.3`, `supports-preserve-symlinks-flag@1.0.0`, `symbol-tree@3.2.4`, `tailwindcss@4.3.3`, `tapable@2.3.6`
- `tiny-invariant@1.3.3`, `tinybench@2.9.0`, `tinyexec@1.6.0`, `tinyglobby@0.2.17`, `tinyrainbow@2.0.0`
- `tinyrainbow@3.2.1`, `tinyspy@4.0.6`, `tldts@7.6.10`, `tldts-core@7.6.10`, `tr46@6.0.0`
- `trim-lines@3.0.1`, `trough@2.2.0`, `ts-dedent@2.3.0`, `tsconfig-paths@4.2.0`, `undici@7.30.5`
- `undici-types@7.16.0`, `unified@11.0.5`, `unist-util-is@6.0.1`, `unist-util-position@5.0.0`, `unist-util-stringify-position@4.0.0`
- `unist-util-visit@5.2.0`, `unist-util-visit-parents@6.1.0`, `update-browserslist-db@1.4.1`, `use-sync-external-store@1.7.0`, `vfile@6.0.3`
- `vfile-message@4.0.4`, `vite@8.2.0`, `vitest@4.1.10`, `w3c-xmlserializer@5.0.0`, `whatwg-mimetype@5.0.0`
- `whatwg-url@16.0.1`, `why-is-node-running@2.3.0`, `ws@8.23.4`, `wsl-utils@0.1.0`, `xmlchars@2.2.0`
- `zod@4.4.3`, `zustand@5.0.14`, `zwitch@2.0.4`

### MIT AND ISC AND BSD-3-Clause

- `victory-vendor@37.4.1`

### MIT OR Apache-2.0

- `@tauri-apps/plugin-dialog@2.9.0`, `@tauri-apps/plugin-fs@2.8.0`, `@tauri-apps/plugin-notification@2.8.1`, `@tauri-apps/plugin-opener@2.7.3`, `@tauri-apps/plugin-window-state@2.5.1`

### MIT-0

- `@csstools/color-helpers@6.1.3`, `@csstools/css-syntax-patches-for-csstree@1.1.17`

### MPL-2.0

- `axe-core@4.14.1`, `lightningcss@1.32.0`, `lightningcss@1.33.0`, `lightningcss-win32-x64-msvc@1.32.0`, `lightningcss-win32-x64-msvc@1.33.0`
