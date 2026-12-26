# Desktop release checklist

Distribution is on hold under decision D2. A version tag starts the installer workflow. Do not create one as part of local development.

## Before tagging

- [ ] Confirm ownership, distribution rights, licence and third-party exceptions with the owner. Record the decision in PROGRESS.md.
- [ ] Repeat the product name and npm and crates.io availability checks. Record the date and scope of the search.
- [ ] Review the project licence, NOTICE, trademark wording, contribution sign-off guidance, dependency notices, font licences and optional model terms.
- [ ] Bump the version together in package.json, src-tauri/Cargo.toml, Cargo.lock and tauri.conf.json. Update the changelog.
- [ ] On a clean private checkout, run `pnpm install --frozen-lockfile`, `just doctor`, `just tokens`, `just gen-types`, `just test` and `just build`. Review generated changes. Run `pwsh scripts/verify-strip.ps1` and require exit code zero with no output.
- [ ] Start from an empty directory with networking disabled. Try the sample, a local document, search, a report, export, bundle verification and restart. Check the request log. Repeat with explicitly permitted sources.
- [ ] For a private [ONNX Runtime build](ONNX.md), check the installed library digest, target, licence, third-party notices and inventory. The default tag workflow omits this optional runtime.
- [ ] Exercise consent and pause paths with local fixtures. Keep unsupported features out of release claims.
- [ ] Capture 1440 × 900 light-theme app screens with fictional data. Replace design previews in site/screens, review all copy, check 1440 and 390 px layouts and confirm every page request is same-origin.
- [ ] Review release links, robots directives and the licence page only after permission to publish.

## Draft

After the owner authorizes a tag, the draft workflow builds unsigned Windows MSI and NSIS, universal macOS DMG, and Linux AppImage and deb installers. The final job gathers the five files, a source dependency inventory in SPDX JSON, and SHA256SUMS. It creates a draft only.

- [ ] Inspect every filename, version, architecture, checksum and inventory entry. Confirm the draft contains no local data.
- [ ] On a clean machine for each OS, compare hashes and try install, offline launch, backup, upgrade and uninstall. Check the Windows reputation prompt and macOS Gatekeeper behaviour.
- [ ] Review draft notes, outstanding limitations and known issues. Keep the draft unpublished for the owner.

## Signing remains off

Windows has two possible routes. Review eligibility for SignPath Foundation after licensing is settled, or procure a commercial code-signing certificate. Keep the signing key with the signing service. Restrict access to reviewed release jobs, sign the binaries and installers, verify the publisher and timestamp, then generate final checksums.

On macOS, obtain an Apple Developer ID certificate through the owner, sign the universal application with the hardened runtime, notarise the distributed image and staple its ticket. Check the result on a clean Mac. Never add a developer key or account credentials to the repository.

Visibility changes, enabling Pages, publication, signing applications and announcements belong to the owner.
