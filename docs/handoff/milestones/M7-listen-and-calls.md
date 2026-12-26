# M7 · Listen and calls

**Outcome.** The app can hear. Part A transcribes a webcast and checks claims as they are said. Part B takes notes on a call the user makes. Part C places a call on the user's SIP line under the fixed rules.

**Read first.** `05-calls.md` in full, `design/screens/12-call-plan-and-approval.png`, `13-live-call.png`, `14-listen-to-a-webcast.png`, the M6 egress gate.

Parts A, B and C are separate deliveries. Push after each. If Part C proves too heavy, ship A and B and record the state in `PROGRESS.md`; the landing page copy must then be adjusted (see `07-landing.md`).

## Part A · Listen

- **M7-T1 Voice module.** `voice/` with traits for VAD, turn detection, speech-to-text and text-to-speech, each fed 16 kHz mono PCM frames. First implementations: Silero VAD and Whisper through the `sherpa-onnx` crate. Model files download on request into the workspace with the licence shown; verify checksums.
- **M7-T2 Measure.** A dev command that transcribes a bundled test clip and reports real-time factor on this machine. Record the numbers in `PROGRESS.md`. Pick the default Whisper size from the result (aim for a real-time factor under 0.5 on CPU).
- **M7-T3 System audio capture.** `capture/` using a cross-platform capture crate (WASAPI loopback on Windows first). Source picker: everything playing, or one application. Handle the OS permission prompts.
- **M7-T4 Listen session.** Tables `calls` (kind `listen`), `call_turns`, `call_recordings`. Streaming transcript with speaker turns (diarisation is optional; start with pause-based turns and let the user name speakers). Stop and save writes transcript, audio and hash.
- **M7-T5 Live claim catch.** Run claim extraction on each completed sentence. For claims with a number, run the claim-against-source check at once and emit a verdict card. Forecasts become tracked claims (M3-T4). Without a model, catch sentences that contain figures and match them to known facts by value and unit.
- **M7-T6 Listen screen.** As designed: Live chip and waveform, transcript with caught phrases in medium weight, Claims caught panel with verdict cards, "Worth asking in the Q&A" with copy buttons. First-use notice about the right to record.

## Part B · Take notes on my call

- **M7-T7 Two-channel capture.** Microphone plus system audio with echo cancellation, recorded as two channels so speakers are separable.
- **M7-T8 Copilot screen.** The Live call layout without agent controls: transcript, a question checklist the user ticks or the app ticks when it hears an answer, suggested follow-ups. The consent line is shown for the user to read out; a "Consent given" button stamps the time. Recording does not start before it.

## Part C · Agent call

- **M7-T9 SIP spike.** Try `baresip` as a sidecar on Windows: register with a test SIP account, place a call, exchange audio through the voice module, send DTMF, hang up, all driven from Rust. Record size and stability in `PROGRESS.md`. If it fails, repeat with `rsipstack` plus a Rust RTP path. Do not use PJSIP.
- **M7-T10 Line set-up.** Settings, Calls: SIP server, user and password stored in the OS keychain; register status; "Test call to my own phone" that plays the disclosure. The SIP host joins the egress allowlist as kind `sip`.
- **M7-T11 Text to speech and turn taking.** Kokoro through ONNX for speech; Smart Turn v3 for end-of-turn; barge-in (stop speaking when the other side starts). Pre-render the disclosure, questions and closing.
- **M7-T12 Call state machine.** States: planned, approved, dialling, disclosure, consent, questions, closing, ended. Encode the ten rules of `05-calls.md` here, not in prompts: no dial without an approval row for this plan; no dial to a number on the do-not-call list; first utterance is the disclosure; no recording before a consent event; hours and attempt limits; the eight-minute stop; decline on possible inside information; no voicemail message; a "do not call again" request writes the number to the list and ends the call.
- **M7-T13 Inside-information guard.** A deterministic first pass (phrases about unpublished results, guidance changes, "between us", "off the record", pending deals) plus a model pass when available. On a hit: speak the fixed decline line, do not store the content as an answer, log a `decline` event with the turn time.
- **M7-T14 Plan and approval screens.** Call list; plan with number and its source, locked opening line, questions with expected type and origin, rule cards from `calls/rules.json`, actions. Open questions created in M2-T6, M4-T4 and M5-T11 appear here ready to add.
- **M7-T15 Live call screen.** Transcript with markers, checklist with captured answers, reply-time chips, Take over, type a line, Keypad, Mute agent, Hang up.
- **M7-T16 After the call.** Answers become claims with verdict Unverified and label "From a person, not a filing", linked to the turn. The call attaches to its thread with transcript, audio and an answers table. The workflow Call verb (M5) now creates real plans.

## Milestone checks

1. Part A: play a recorded earnings call on the machine; the transcript appears within a few seconds of speech; at least one numeric claim gets a verdict against sample filings; Stop and save produces files whose hash matches the database.
2. Part B: a two-person test call yields a two-channel recording that starts only after "Consent given".
3. Part C tests, all automated against a local SIP test peer: no approval row means no dial; the first agent audio is the disclosure; a "no" to recording yields no recording file; a simulated inside-information sentence produces a decline event and no answer row; a simulated "do not call again" adds the number to the do-not-call list and a second plan for that number cannot be approved; the call ends by eight minutes.
4. The egress log shows SIP registration and call rows with duration and no payload.
5. Compare with the three screens. `scripts/verify-strip` prints nothing. Push after each part.
