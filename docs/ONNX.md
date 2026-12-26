# Package the local ONNX Runtime

The ordinary desktop build and draft workflow omit the optional runtime. Use this private build path for PP-OCR and optionally Smart Turn. The speaking feature also needs the separate speech recognition and synthesis dependencies. This checkout contains no approved CPU library, publisher hashes or model pack.

## Prepare a reviewed directory

Keep the inputs outside the repository. Review the CPU library's source, redistribution terms, signature, native dependencies and compatibility with the pinned `ort` crate. Use the final binary for this target. Preserve the supplier's licence and third-party notices. Obtain the expected digests independently. A manifest supplied alongside an unknown binary cannot establish trust.

| Build host | Manifest target | Required library |
| --- | --- | --- |
| Windows x64 or Arm64 | `x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc` | `onnxruntime.dll` |
| Linux x64 or Arm64 | `x86_64-unknown-linux-gnu` or `aarch64-unknown-linux-gnu` | `libonnxruntime.so` |
| macOS on either CPU | `universal-apple-darwin` | `libonnxruntime.dylib` containing both architectures |

The directory needs four regular files. Supply the library (up to 512 MiB), `LICENSE` and `ThirdPartyNotices.txt` (up to 4 MiB each) and a UTF-8 `runtime.json` (up to 8 KiB). Use a real file for each input, including any versioned library normally accessed through a symbolic link.

The manifest has exactly four fields.

| Key | Value |
| --- | --- |
| `version` | Integer `1` |
| `runtimeVersion` | The reviewed release as a string with three numeric parts |
| `target` | The exact build target from the table |
| `sha256` | An object keyed by the exact library name, `LICENSE` and `ThirdPartyNotices.txt`. Each value is the file's 64-character lowercase SHA-256 digest. |

## Build privately

With project dependencies and platform tools available, run `pnpm desktop:build:onnx <directory>`. Append `--agent-voice` to include speech and turn detection. The wrapper takes local inputs only. Normal build dependencies still apply. It checks the declared target and file digests, stages only those four files and retains the starter data. It does not inspect the native architecture or ABI. Check those separately.

The installer places the files under `resources/onnx` in Tauri's resource directory. The app checks the library against a digest compiled into the executable before the first dynamic load. If the library is missing or changed, the app reports an error and skips that load. A reviewed build never falls back to the working directory, the executable directory or a workspace model pack. Manual Cargo feature builds without a compiled digest still expect a trusted library beside the executable.

## Before distributing a build

Keep distribution on hold under D2. When checking the optional build, run `node --test scripts/build-with-onnx.test.mjs` and the feature-specific Rust tests. Check the installed files after any signing or stripping, which can change their bytes. Verify hashes and notices, add this binary to the installer inventory, exercise both CPU architectures where applicable and try a missing or changed library in a disposable copy. Check one known scan and, for voice, a local turn fixture offline. Models use their own [OCR](OCR.md) and [voice](VOICE.md) review steps.
