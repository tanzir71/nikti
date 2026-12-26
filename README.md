# Nikti

Nikti is a local desktop workbench for checking a portfolio against evidence. You can open a sample portfolio, ask a question about a company, inspect the underlying records and generate a cited report. Rust extracts and calculates financial figures. A model is optional for drafting and interpretation.

## Run on Windows

Use the Node version in `.node-version`, pnpm 10.14, Rust through rustup with the pinned toolchain, and `just`. Install the Visual Studio C++ Build Tools with the Windows SDK and the WebView2 runtime. The first build needs access to package registries.

```powershell
pnpm install --frozen-lockfile
just doctor
just dev
```

## Design references

The [design index](docs/handoff/02-design.md) maps each Figma frame to a [local export](design/screens/). The full-window Storybook examples use fictional data at the design's 1440 × 900 reference size. They share the app's components and local fonts. Workspace content, permission prompts and offline states can change what appears.

| Figma | Storybook |
| --- | --- |
| 01–04 | Guided UX / Start screen → DeskWithSidebar, ReviewWithEvidence, ClaimsLedger, WatchlistSweep |
| 05–09 | Guided UX / Start screen → LibraryExplore, CompanyOverview, ReportMemo, QuarterlyCheck, GraphLanes |
| 10–11 | Guided UX / Start screen → ThisDevice and Workbench / First run → Ready |
| 12–14 | Guided UX / Start screen → CallPlan, AgentConversation, ListeningLive |
| 15 | Guided UX / Pilot → ReviewFiling |

Each has a dark variant. The example conversations use local controls and do not call or record anyone. ReviewFiling stops at approval. The examples do not establish that the installed desktop build matches the design.

## First session

1. Choose the workspace folder and review the sources in first run. Use offline mode for local work.
2. Open the sample workspace for fictional companies or import a PDF, a Word document or a holdings workbook into your own workspace.
3. Start a thread, inspect a cited record and review any gaps before exporting a report. Use the Library to return to the original source.

## Privacy, sources and keys

There is no application account. The local database and document files start under the application data directory for `com.tanziro.nikti`. On Windows this is under `%APPDATA%\com.tanziro.nikti`. Use Settings → Workspace and backup before moving data. Copies can include sensitive documents, notes and audio. Keep them private.

Settings → Network shows enabled hosts, permitted and blocked requests and byte counts. Offline mode blocks requests through the app’s network gate, including model requests. The sample database is separate. The manual update check in About asks once before reading the latest public release tag from api.github.com. It never installs software.

Choose public sources in Settings. SEC EDGAR requires a contact address for the request header. You can work from saved documents without enabling a source. Keep service keys out of documents, prompts, repository files and support logs. Optional one-time previews are available for [FRED series](https://fred.stlouisfed.org/docs/api/fred/series_observations.html), [Companies House profiles](https://developer-specs.company-information.service.gov.uk/companies-house-public-data-api/reference/company-profile), [EDINET filing lists](https://disclosure2dl.edinet-fsa.go.jp/guide/static/disclosure/download/ESE140206.pdf) and [Alpha Vantage quotes](https://www.alphavantage.co/documentation/). In Settings → Sources, save your own key in the operating system credential store, enable its host and enter a lookup term. These previews are separate from the evidence used for financial calculations. Linux builds need D-Bus development headers and a Secret Service provider.

For optional inference, choose a local endpoint and model under Models. Review the endpoint and payload permissions before using any remote service. A remote endpoint can see the material sent to it. Keep confidential work local. The ignored developer environment file is optional.

## Scanned PDFs

Library tries local text recognition for PDFs with no extracted text. Windows uses its native recognizer by default. The optional [PP-OCR engine and model pack](docs/OCR.md) can be configured under Settings → Models. Open a saved scan to retry recognition and check figures against the original pages.

## Calls and consent

Prepare questions in Calls, then use your own phone or meeting application. The current default build supports typed notes. Automated dialling is disabled. Get everyone’s permission before recording and confirm you have the right to record a webcast. The optional `voice` feature needs a trusted local Whisper and Silero pack. In Settings → Voice, [install a local folder or review a download manifest](docs/VOICE.md). Installation checks the files against the manifest. A checksum supplied with a pack does not establish who produced it.

**Settings → Calls** can store an existing SIP line in the operating system keychain. The carrier host is visible in Network, initially disabled. Permitting that host does not register a line or approve a call. Removing the line revokes the permission first. The SIP transport is still pending. The optional [speaking pack](docs/VOICE.md#speaking-and-turn-detection) adds a local preview of the locked disclosure on a saved agent plan.

In the voice build, **Listen to a webcast** offers audio-only capture of the default Windows playback device. Confirm the separate prompt only if it is safe to include all applications and notification sounds. For one application, use the system picker and select a window that offers audio sharing. Some systems cannot share individual windows with audio. Copilot uses the picker with a separate microphone channel. Neither path starts an agent call.

Copilot can screen a selected answer for possible inside information. Its fixed rules always apply. The optional second check sends the digit-masked answer to a configured model on this computer. A flagged turn is replaced with a decline and excluded from the saved answers. If the model is unavailable or times out, the fixed rules still apply.

After **Stop and save**, open the transcript from Calls or the originating thread’s Coverage panel. Select a timestamp to play up to 30 seconds from the saved recording. Playback checks the file digest and requires a recorded permission event. Typed notes have no audio.

## Pilot

Pilot is experimental and off by default. Enable it in Settings, then open the Pilot panel. Enter a public HTTPS register page or PDF and review the plan. Reading a new site requires permission. Every PDF needs a separate decision. Pilot reads static pages without scripts, browser cookies or redirects. Follow a link after reviewing its address or go back to saved results. An optional isolated Playwright provider can show a text extract or static page. Searches on supported registers require page views and approval of the exact public term and address every time. Windows also has an experimental read-only Excel range import. Approve the exact window, sheet and range each time. Saving a [range image](docs/PILOT.md#importing-a-visible-excel-range-on-windows) is a separate choice, off by default. Other desktop control is unavailable. Escape pauses a request inside the app and pressing it twice stops the session. A completed import remains in the Library.

[Pilot and local providers](docs/PILOT.md) describes optional local MCP discovery, browser previews and how to review provider permissions. No external provider is bundled.

For a sanctions workflow, **Refresh enabled lists before screening** is optional. A run can retrieve the OFAC and UN files enabled in Settings. Each request is logged. Company names are compared locally. Rehearsals and existing workflows without that option read saved copies. The review shows which lists were used, when they were fetched and any failed refresh. A missing or expired list requires review.

The **Workspace and backup** panel also offers an opt-in operating system timer for due sweeps and workflows. It is disabled by default. It starts the installed application with the --run-due argument without opening the desktop interface. A pending question, call or download remains in Activity until reviewed. Turn the timer off before moving or uninstalling the executable.

## Installer status

No public installers are available. Draft builds are unsigned. Windows SmartScreen may warn about an unrecognised application and macOS Gatekeeper may block it. Check the source and publisher before opening any installer. On Windows use `Get-FileHash -Algorithm SHA256 -LiteralPath .\installer.msi`. On macOS use `shasum -a 256`, and on Linux use `sha256sum`, with the actual installer path. Compare the complete digest against the matching entry in the trusted release’s SHA256SUMS. Discard the download if it differs.

See the [release checklist](docs/RELEASE.md) and [private reporting guidance](SECURITY.md).

## Verify changes

| Command | Purpose |
| --- | --- |
| `pnpm build` | Check TypeScript and build the web interface |
| `just gen-types` | Refresh the TypeScript contracts from Rust |
| `just sample-data` | Build the sample files under `target/sample-data` and check names against bundled records |
| `just measure-voice` | Time CPU speech recognition against the bundled synthetic briefing using the installed local voice pack |
| `just test` | Run the interface and Rust suites |
| `just build` | Build the desktop application and installers |
| `pwsh scripts/verify-strip.ps1` | Check for prohibited files, strings and history before a push. Success produces no output |

Sample validation covers only the bundled company snapshots. It cannot rule out all real-world name collisions.

### Measuring local speech

The optional voice build requires local Whisper and Silero models installed from Settings. The developer command uses the same channel processing, speech detection and transcription as Listen. It reads the bundled English fixture and the installed models. The fixture contains mono 16 kHz signed 16-bit little-endian PCM synthesized offline with Windows desktop speech. The reported real-time factor divides processing time by clip duration and excludes model loading. Compare the printed transcript with [the script](src-tauri/sample/briefing.txt) before interpreting the timing. A factor below 0.5 is the CPU target.

## Distribution

Keep this repository private while distribution rights and the project licence are pending. See [licence status](LICENSE-PENDING.md) and [third-party notices](THIRD-PARTY-NOTICES.md).
