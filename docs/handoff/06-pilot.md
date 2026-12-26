# 06 · Pilot (voice and screen agent)

Screen: `15-pilot.png`. Built in M8.

## Background

OpenAI released Skydive, a real-time voice and screen agent inside the ChatGPT desktop app, on 14 Dec 2026 (macOS) and 18 Dec 2026 (Windows). It is closed: no API, SDK or open protocol. A wave of open-source alternatives followed within days. All are under two weeks old at the time of writing, so none is a safe dependency yet. Their full-duplex "live" voice modes all rely on a cloud realtime API; local voice means push-to-talk or voice-activity-gated dictation.

Pilot is Nikti's own agent, built in Rust inside the app, using those projects as design references and offering a way to connect one of them over MCP for users who want it.

## What Pilot is for

Narrow, evidence-gathering jobs that end with a file or a reading in the Library:

- "Get Meridia's latest annual report from the filings register and compare it with last year's."
- "Open this regulator page and read me the table of fines for the company."
- "Export the last four quarters from this spreadsheet I have open into the watchlist."

It is not a general desktop assistant. It cannot pay, trade, send messages or email, change system settings or install software.

## Design

```text
goal (spoken or typed)
  -> plan (steps the user can read)
  -> loop: observe -> decide -> (approval if needed) -> act -> verify
  -> result lands in the Library or a thread, with a step log
```

- **Observe.** On Windows: the accessibility tree through the `uiautomation` crate, plus the native OCR the app already uses (`Windows.Media.Ocr`) for what the tree does not expose, plus a screenshot through `xcap` for the user-visible preview. Use a perceptual hash to skip unchanged frames. Text-first observation lets a text-only local model drive most steps; a vision model is optional.
- **Act.** Prefer accessibility actions (invoke, set value). Fall back to synthetic input through `enigo`. Windows blocks input into elevated windows (UIPI); say so when it happens.
- **Browser jobs.** Use Playwright MCP (Apache-2.0, Microsoft) through the app's MCP client. It works from accessibility snapshots, runs in an isolated profile, and needs Node 18+. Its own README says it is not a security boundary, so the app's allowlist and approvals sit in front of it.
- **Voice.** Push-to-talk on `Ctrl J` using the same speech-to-text as Calls. Spoken replies are short status lines through the same text-to-speech, and can be turned off.
- **Model.** The configured local model. Small open models score roughly 27 to 48 percent on OSWorld-Verified against 80 to 90 for the leading cloud models (figures as of Aug to Dec 2026), so keep jobs short, verify each step, and stop early with a clear message when a step fails twice.
- **Platforms.** Windows first. macOS and Linux get the browser path (Playwright MCP) in M8 and the desktop path later; Wayland is fail-closed.

## Permissions (fixed table, shown in the panel and in Settings)

| Action | Rule |
|---|---|
| Look at the screen | Allowed while Pilot is on; a visible "Pilot is watching" state is always shown |
| Click and type | Asks the first time on each site or app; the user may allow once or always for that site or app |
| Download a file | Asks every time, showing file name, size, origin and where it will be saved |
| Fill a form with data from the workspace | Asks every time, showing the values |
| Password fields, one-time codes, payment fields | Never read, never typed. Pilot stops and asks the user to do that step |
| Pay, trade, send a message or email, delete files | Never |
| Elevated windows, system settings, installers | Never |

Other rules:

- **Local confirmation only.** An approval can come only from a click or key press in the Pilot panel. Nothing on screen, in a web page, in a document or from an MCP server can grant it. Text Pilot reads on screen is data, never instructions; if a page tells it to do something, it reports that to the user instead of doing it.
- **Hands back instantly.** Moving the mouse or pressing a key pauses Pilot. `Esc` twice stops the session. A stop cannot undo a click that already landed; the step log shows what was done.
- **Separate browser profile.** Browser jobs never run in the user's signed-in profile.
- **Site and app allowlist.** Pilot works only in apps and on sites the user has allowed; a new one triggers the approval card.
- **Everything is logged.** `pilot_steps` keeps the observation hash, the action, the target description and the result; `pilot_approvals` keeps each decision.
- **Egress.** Pilot's browser traffic is the user's own browsing in the isolated profile and is listed in the egress log under kind `pilot` with host and bytes only.

## Connecting other agents

The MCP client added in M8 lets the user add an external agent as a tool provider. Document, do not bundle:

| Project | Licence | Why it is on the list |
|---|---|---|
| Playwright MCP | Apache-2.0 | Browser tool set; the default for browser jobs |
| DeskDive (`lymvista/DeskDive`) | MIT or Apache-2.0 | Rust, Windows binary, local Ollama and Whisper, MCP tools, risky actions need a local confirm that MCP callers cannot give |
| Freefall (`walidboulanouar/freefall`) | MIT | Most popular alternative; MCP over stdio and loopback HTTP; Windows build is an unsigned preview |
| opensky (`saadkamal/opensky`) | MIT | Runs offline on Windows with a small vision model; Electron app with a CLI only. Probably the upstream of the owner's `tanzir71/opensky` fork (not confirmed) |
| `Jihoo125/skydive` | MIT | Same stack as this app (Tauri 2, Rust, React) with UI Automation, native OCR and approvals. One commit and no release when checked: read it as a design reference only |

For each MCP server the user adds: show the exact command that will run, pin it, ask for consent once, give it its own allowlist entry, and never pass workspace secrets to it. Follow the MCP local-server security guidance for the 2026-07-28 spec.

Avoid: Skyvern (AGPL), Stagehand's MCP (needs a hosted key), Browser Use defaults (cloud by default), UI-TARS desktop (archived 9 Nov 2026).

## Panel

Floating, always on top, 396 px wide: header with state chip (Listening, Working, Waiting for you, Paused) and the stop hint; "You said" card; plan with done, current and pending steps; approval card when needed (what, from where, where it goes; Allow once, Always on this site, No); the permission table; footer with the push-to-talk button and "Moving the mouse hands control back to you". On screen, the current target is outlined in the accent colour with a small "Pilot" label by the pointer.

## Risks to keep in front of the implementer

- Prompt injection from on-screen content is the main risk for any screen agent; published attack success rates range widely. The rules above (local confirmation only, read-as-data, no credentials, no irreversible actions, allowlist) are the mitigation. Add tests for each.
- Unsigned binaries trigger SmartScreen, and input injection can look suspicious to security software. Signing is handled in M9.
- Latency and accuracy with small local models are unproven for this use. Treat M8 as an experiment behind a setting labelled "Experimental" until it has been used on real tasks.
