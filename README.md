# Nikti

Nikti is a local desktop workbench for checking a portfolio against evidence. You can open a sample portfolio, ask a question about a company, inspect the underlying records and generate a cited report. Rust extracts and calculates financial figures. A model is optional for drafting and interpretation.

## Run on Windows

Use the Node version in `.node-version`, pnpm 10.14, Rust through rustup with the pinned toolchain, and `just`. Install the Visual Studio C++ Build Tools with the Windows SDK and the WebView2 runtime. The first build needs access to package registries.

```powershell
pnpm install --frozen-lockfile
just doctor
just dev
```

Start with the sample workspace. It uses fictional companies in a separate database. Leave online sources disabled to work entirely from local evidence. Look at the citations before relying on a figure. When the evidence is missing, import the corresponding document.

## Data and model settings

The desktop app starts offline. The local and sample databases live under the app data directory for `com.tanziro.nikti`. On Windows, look under `%APPDATA%\com.tanziro.nikti`. Removing those files can destroy work. Export needed data first.

No configuration file is needed. For local inference, copy `.env.example` to the ignored `.env.desktop`, uncomment the base URL and model, and set both to match your local service. Restart `just dev`. Keep credentials out of source control and exports. Remote inference requires an explicit HTTPS host, key and provider settings. Keep confidential uploads disabled unless you intend to share that material.

The SEC connector requires `NIKTI_SEC_USER_AGENT` with a real contact email in the runtime environment. It does not supply a developer's email. Offline workflows do not need it.

## Verify changes

| Command | Purpose |
| --- | --- |
| `pnpm build` | Check TypeScript and build the web interface |
| `just gen-types` | Refresh the TypeScript contracts from Rust |
| `just sample-data` | Build the sample files under `target/sample-data` and check names against bundled records |
| `just test` | Run the interface and Rust suites |
| `just build` | Build the desktop application and installers |
| `pwsh scripts/verify-strip.ps1` | Check for prohibited files, strings and history before a push. Success produces no output |

Sample validation covers only the bundled company snapshots. It cannot rule out all real-world name collisions.

## Distribution

Keep this repository private while distribution rights and the project licence are pending. See [licence status](LICENSE-PENDING.md) and [third-party notices](THIRD-PARTY-NOTICES.md).
