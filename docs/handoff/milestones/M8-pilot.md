# M8 · Pilot

**Outcome.** The user can say or type a retrieval job and watch the app do it in a browser or a desktop app, with an approval before anything that matters. Ships behind a setting labelled "Experimental".

**Read first.** `06-pilot.md` in full, `design/screens/15-pilot.png`, the M6 egress gate, the M7 voice module.

## Tasks

- **M8-T1 MCP client.** `mcp/` using the `rmcp` crate over child-process stdio, targeting the current MCP spec. Server registry in `mcp_servers`: the exact command, arguments, working directory, a hash of the command line (pinned), consent time, allowed tools. Show the command and ask before the first start. Never pass workspace secrets in the environment. Each server's network use is the server's own; state that in the consent dialog.
- **M8-T2 Browser path.** Add Playwright MCP as a suggested server (requires Node 18+; detect it and explain if missing). Always start it with an isolated profile under the workspace. Wrap its tools: navigate and read are allowed on allowlisted sites; click and type ask on a new site; download always asks.
- **M8-T3 Pilot session and loop.** `pilot/` with tables `pilot_sessions`, `pilot_steps`, `pilot_approvals`, `pilot_permissions`. Loop: observe, decide, approval if the action class needs it, act, verify the expected change, log. Stop after two failed attempts at a step and say what was seen.
- **M8-T4 Planner.** From the goal, produce a short plan of readable steps. Deterministic templates for the common jobs (fetch a filing from a register page, download a named document, read a table from a page, import from an open spreadsheet); model planning otherwise. The plan is shown before anything runs.
- **M8-T5 Approvals.** The approval card (what, from where, where it goes; Allow once, Always on this site, No). Approvals are accepted only from input events in the Pilot panel's own window. Write tests that simulate "approval" text in page content, in a document and in an MCP tool result, and assert none of them unblocks a step.
- **M8-T6 Hard refusals.** Detect password, one-time-code and payment fields (accessibility role, input type, autocomplete hints, nearby labels) and stop with "This step needs you". No action classes exist for paying, trading, sending messages, deleting files, changing settings or installing software; a plan that needs one is refused at planning time.
- **M8-T7 Hand-back.** A global input hook: mouse movement or a key press by the user pauses Pilot at once; `Esc` twice ends the session. Resume is explicit.
- **M8-T8 Desktop path on Windows.** Observe with the `uiautomation` crate and the app's native OCR; preview with `xcap`; act with accessibility patterns first, `enigo` second. App allowlist. Report clearly when a window is elevated and cannot be driven.
- **M8-T9 Voice.** Push-to-talk on `Ctrl J` using the M7 speech-to-text; optional short spoken status lines.
- **M8-T10 Panel and overlay.** The floating panel as designed, plus an on-screen outline of the current target with a "Pilot" label by the pointer, and a persistent "Pilot is watching" indicator while a session is open.
- **M8-T11 Results land in the app.** Downloads go to the workspace and into the Library with source `pilot` and the step log attached; readings become evidence cards with a screenshot of the region and the page address.
- **M8-T12 External agents (documentation and one test).** Document how to add DeskDive or Freefall as MCP servers. Verify one of them end to end if it installs cleanly; otherwise note it. Do not bundle any of them.
- **M8-T13 Workflow verb.** The Fetch verb from M5 now creates a Pilot session that waits for approval.

## Milestone checks

1. "Get the latest annual report for [sample company] from [a public register page] and add it to the Library" completes with one download approval, and the file appears in the Library with its step log.
2. Tests pass for: injected approval text is ignored; a password field stops the session; a payment-like goal is refused at planning; mouse movement pauses within one frame of input; no download happens without an approval row.
3. Pilot traffic appears in the egress log under kind `pilot`.
4. With the Experimental setting off, the Pilot button explains what it is and nothing else runs.
5. Compare with the screen. `scripts/verify-strip` prints nothing. Push.
