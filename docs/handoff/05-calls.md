# 05 · Calls

Screens: `12-call-plan-and-approval.png`, `13-live-call.png`, `14-listen-to-a-webcast.png`. Built in M7.

## What "all local" means here

Speech-to-text, the language model, text-to-speech, turn taking, call control, transcripts and recordings run on the user's machine. Reaching a public phone number cannot be local: a carrier is always in the path. The app has no line of its own. The user brings one (a SIP account), and the interface says so plainly: "The phone carrier is the one outside part."

## Three modes, built in this order

| Mode | What it does | What the user supplies | Milestone part |
|---|---|---|---|
| **Listen** | Captures system audio (a webcast, an earnings call, a meeting) and transcribes it live. Catches claims and checks them as they are said. No bot joins anything | Nothing | M7 part A |
| **Take notes on my call** | The user talks on any calling app. Microphone plus system audio are transcribed on two channels. The app suggests follow-up questions on screen | Their usual calling app | M7 part B |
| **Agent call** | The app dials on the user's SIP account, asks a prepared list of questions, and brings back the answers | A SIP account from any provider | M7 part C |

Not in scope for the first release: the user's own mobile over Bluetooth or an Android bridge (shown in the design as "experimental", leave it as a disabled row), a PBX for teams, batch campaigns, voice cloning, inbound calls.

## Pipeline

One engine, different audio endpoints. Keep it transport-agnostic: 16 kHz mono PCM frames in and out, DTMF events, call state. Resample at the edge for 8 kHz telephone legs.

```text
audio in  ->  VAD (Silero)  ->  turn end (Smart Turn v3)  ->  STT (Whisper or Moonshine via sherpa-onnx)
          ->  agent step (script first, local model for phrasing)  ->  TTS (Kokoro)  ->  audio out
```

- **Script first.** Questions, the disclosure and the closing are pre-written and pre-rendered. The model is used to understand answers, pick the next question and phrase a clarification. It never states a figure of its own.
- **Structured capture.** Each question has an expected answer type (a date, yes or no, a number, free text). The answer is saved with the turn's start and end time.
- **Latency.** Published figures for local stacks on Apple Silicon are about 0.5 to 0.8 s voice to voice with small models and 1.4 to 2.5 s with 4 to 8B models. No measured figures were found for CPU-only Windows laptops. Measure on the development machine in M7-T2 and show the last call's reply time in the Line panel.
- **Models.** Downloaded on first use into the workspace folder, with the licence shown. Whisper covers Arabic and other languages; Moonshine is English only and faster.

## Rules built into the call state machine

These are not settings. A call cannot be configured around them.

1. **Approval.** Each agent call needs the user's approval of that specific plan (number, questions, time). Workflows can prepare a plan; they cannot approve it.
2. **Disclosure.** The first thing said is fixed: that the caller is an automated assistant, who it calls for ("an independent analyst", or the name the user sets), a number to call back, and that the call is recorded and transcribed, followed by "Is that all right with you?". The disclosure cannot be edited out or moved.
3. **Consent before recording.** The app cannot know which rule applies to the person who answers, so it treats every call as needing everyone's consent. Recording and transcription of the other party start only after a clear yes. If the answer is no or unclear, the agent offers to continue without recording; if that is refused too, it thanks them and hangs up. The consent turn is stored as an event with its time.
4. **Hours and limits.** Calls only between 09:00 and 17:00 at the destination's local time on business days. One attempt per approval. No voicemail message. A hard stop at 8 minutes unless the user is listening and extends it.
5. **Inside information.** The agent never asks for non-public information. If something that sounds non-public is offered (for example current-quarter trading ahead of results), it declines, says it will leave that out, does not record the content as an answer, and logs a "declined" event. The transcript keeps the moment so the user can judge it.
6. **A person can always step in.** Take over (the user speaks), type a line for the agent to say, mute the agent, send keypad tones, hang up.
7. **A synthetic voice, not a person's.** No cloning. The voice is chosen from the bundled set.
8. **Answers are statements from a person.** They are saved as claims with verdict Unverified and the label "From a person, not a filing", linked to the recording time, and re-checked when the next filing arrives.
9. **Everything is logged.** Plan, approval, dial, consent, each turn, each decline, takeover, hang-up, with hashes of the recording file.
10. **"Do not call again" is final.** If the person asks not to be called again, the agent confirms, ends the call politely and writes the number to a local do-not-call list at once. The list is checked before every dial; a plan for a listed number cannot be approved. Only the user can remove an entry, in Settings, Calls.

## Jurisdiction table

Ship a small data file, `calls/rules.json`, that maps a destination (country, and US state where relevant) to: whether all parties must consent to recording, whether an automated-voice disclosure is required, and local calling hours. The disclosure and the consent question are always spoken, so the table only changes how strictly a missing "yes" is handled and what the plan screen shows.

Seed it from the research report (`research/`, calling notes section 7), for example: US federal law treats AI voices as "artificial" under the TCPA (FCC ruling of 8 Feb 2024); recording is one-party federally but all-party in California, Florida, Maryland, Massachusetts, New Hampshire, Pennsylvania and Washington, with nuanced all-party-type rules in Illinois, Montana, Delaware and Connecticut; the EU AI Act's transparency duty to tell people they are talking to an AI has applied since 2 Aug 2026. Several entries in the research are marked unverified (UK, Saudi Arabia, Bangladesh, carrier acceptable-use rules). Mark each row with a `verified` flag and show "check local rules" when it is false. The plan screen must state that this is not legal advice.

When a listed company's staff are called, selective-disclosure rules (Reg FD in the US, MAR in the EU) bind the company, and one-to-one analyst calls are a known risk area. Rule 5 above is the product's answer; keep it prominent.

## Listening to a webcast

- Source picker: "Everything playing on this computer" or one application window. Use the platform capture API through the audio capture crate (WASAPI loopback on Windows). macOS needs the system audio permission.
- A red "Listening" chip and a waveform are always visible while capture is on. Stop and save ends capture and writes the transcript, the audio file and its hash to the workspace.
- Live claim catch: as each sentence completes, run the existing claim extraction on it; for claims with a number, run the claim-against-source check immediately and show the verdict card. Forecasts are marked "Tracked".
- "Worth asking in the Q&A": two or three suggested questions drawn from disputed or contradicted claims, each with a copy button.
- The user is responsible for having the right to record what they listen to. Show this once, the first time Listen is used.

## SIP

- Preferred: `baresip` (BSD-3) shipped as a sidecar and driven over its TCP JSON control interface: register, dial, hang up, DTMF, audio through a virtual device or its audio file module. Verify its Windows build and size early (M7-T7); if it is not good enough, fall back to `rsipstack` (MIT, signalling only) with an RTP implementation in Rust.
- Do not use PJSIP (GPL or commercial).
- Credentials (SIP user, password, server) live in the OS keychain. The SIP server host is added to the egress allowlist as kind `sip` and every registration and call appears in the egress log with duration, never with audio.
- "Test call to my own phone" in the Line panel dials the user's own number and plays the disclosure, so they hear what others will hear.

## Screens and states

- **Call list** grouped Waiting for you, Scheduled, Done. Each item: kind icon, who, question count or duration, where it came from (thread, graph, workflow).
- **Plan**: who and number (with the source of the number), the fixed opening line with a lock, questions with expected answer type and origin, three rule cards (Recording, Hours and limits, Inside information), actions Approve and call now, Schedule, I will call myself.
- **Live**: transcript with times and speaker labels, inline markers (consent recorded, answer captured, declined), a live line with a waveform, question checklist with captured answers, reply-time chips, controls.
- **After**: the call opens as a thread attachment with transcript, audio player, answers table and the claims created.
- Empty state for Calls: explains the three modes in one line each and offers "Listen to a webcast" as the first action, because it needs no set-up.

## Data and commands

Tables and commands are listed in `03-architecture.md`. Recordings are files in `workspace/calls/<call id>/` with a SHA-256 in `call_recordings`. Deleting a call deletes its audio; the event log row stays with a "deleted by user" marker.
