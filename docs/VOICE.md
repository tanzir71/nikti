# Speech models

The optional `voice` build runs Whisper and Silero on this computer. The default build accepts typed notes. No model pack, manifest or preferred Whisper size is bundled.

## Install offline

Open **Settings → Voice → Choose model folder** in your own workspace. Select a local folder from a trusted source. It must contain the four files below and a `sha256.json` object mapping each file name to its lowercase SHA-256 digest. The total must be at most 2 GiB. Keep the publisher’s licence terms with your original pack.

| File | Purpose |
| --- | --- |
| `encoder.onnx` | Whisper encoder |
| `decoder.onnx` | Matching Whisper decoder |
| `tokens.txt` | The vocabulary for that pair |
| `silero_vad.onnx` | Silero voice activity detector |

## Download from a reviewed manifest

Obtain a version 1 `voice-pack.json` locally from a publisher you trust. Confirm the publisher and the digests through a trusted distribution channel. Anyone can write a publisher name into a manifest. Check that the licence for each model permits your use.

With network access enabled, select **Settings → Voice → Review download manifest**. The app shows the declared publisher, the total size and each file’s address, size, licence and digest. Cancel to leave without a request. Approving the download permits one GET per listed file. The network log records each destination and byte counts. There is no permanent host permission.

The manifest must be a UTF-8 JSON object of up to 32 KiB. It has exactly these fields.

| Field | Value |
| --- | --- |
| `version` | Integer `1` |
| `name` | Pack name including model size or version |
| `publisher` | Publisher name |
| `files` | An object with exactly the four file names listed above as keys |

Each value in `files` has four required fields.

| Field | Value |
| --- | --- |
| `url` | Canonical public HTTPS file URL of at most 190 characters. Use a domain name and direct path. No redirects, credentials, nonstandard ports, query or fragment. |
| `bytes` | Positive integer giving the exact uncompressed file length |
| `sha256` | 64 lowercase hexadecimal characters |
| `licence` | Licence identifier from the publisher |

Names and licence identifiers are limited to 60 ASCII characters. Use letters, digits, spaces or `.,+-_()/`. Choose files compatible with the app’s sherpa-onnx runtime. An archive or a web page will not work.

**Cancel download** stops a transfer. The app checks the byte counts and digests and tries to load both models locally in a staging directory. Only a successful load can install the directory at `models/voice` in the workspace. A downloaded pack includes a copy of the reviewed manifest and the checksums. Installation never replaces an existing pack.

## Speaking and turn detection

The optional `agent-voice` build includes the speech recognition engine and adds a separate local pack for Kokoro and Smart Turn v3. Smart Turn uses the [packaged ONNX Runtime](ONNX.md), shared with [PP-OCR](OCR.md). No carrier is required to preview the disclosure. Registration, test calls and live dialing remain unavailable.

Open **Settings → Voice → Speaking and turn detection**. Choose a trusted local folder with the five files below and a `sha256.json` checksum map. The alternative download path uses a reviewed `agent-voice-pack.json` in the same format as the speech recognition manifest. Each asset needs its own HTTPS address, licence, byte count and SHA-256. Check redistribution terms for each asset separately. No speaking pack, publisher signature or manifest is supplied.

| File | Expected content | Maximum |
| --- | --- | --- |
| `kokoro.onnx` | Kokoro model compatible with sherpa-onnx | 512 MiB |
| `tokens.txt` | Tokens matching that model | 4 MiB |
| `voices.bin` | Matching built-in speakers | 256 MiB |
| `espeak-ng-data.zip` | A single `espeak-ng-data/` tree including English phoneme data | 32 MiB compressed, 64 MiB unpacked |
| `smart-turn-v3.onnx` | Single-input model accepting `input_features` in shape 1 × 80 × 800 and returning one probability | 128 MiB |

Installation prepares a short synthetic phrase in memory and checks the turn model input and output before making the pack available. The installer records the model's speaker count in `speakers.json`. Do not include that generated file in the checksum map. The engine loads only built-in synthetic voices. It has no reference-voice input.

Open a saved agent plan with a callback number. Choose a voice in **The first thing it says** and press **Hear opening**. The app regenerates the fixed disclosure locally from the saved plan. Switching plans, closing the screen or moving focus away stops preview playback. This action does not approve a call, open a microphone or create a recording.

### Native call audio

The renderer uses the [sherpa-onnx offline synthesis API](https://docs.rs/sherpa-onnx/2.0.1/sherpa_onnx/struct.OfflineTts.html). The native call component prepares the disclosure, consent alternative, fixed declines, questions and goodbye before consuming an approval. Audio is converted to 16 kHz mono PCM and delivered in 20 ms frames. An interruption suppresses playback. The disclosure must finish before a positive consent event is accepted.

The detector uses [Smart Turn's reference preprocessing](https://github.com/pipecat-ai/smart-turn/blob/main/inference.py) with [Whisper features](https://github.com/huggingface/transformers/blob/main/src/transformers/models/whisper/feature_extraction_whisper.py). It processes up to the final eight seconds of a turn at a silence boundary. Pauses never imply agreement. Model compatibility, output quality and timing have not been measured in this build.

### Call controls

The optional **Settings → Voice → Call controls** pack uses the [sherpa-onnx keyword detector](https://github.com/k2-fsa/sherpa-onnx/blob/master/sherpa-onnx/rust/sherpa-onnx/src/kws.rs). Use a compatible [English Zipformer keyword model](https://github.com/k2-fsa/sherpa-onnx/blob/master/sherpa-onnx/python/tests/test_keyword_spotter.py#L45-L59) with its matching BPE vocabulary. The local folder needs `encoder.onnx`, `decoder.onnx`, `joiner.onnx`, `tokens.txt` and `sha256.json`. For a download, review a trusted `call-controls-pack.json` containing the same four assets using the version 1 format above. The app supplies the phrase lists. Installation checks the digests and runs a silent input through the detector before publishing the pack.

The native call policy considers an isolated English “yes” only after disclosure finishes. Conflicting words, missing timestamps and ambiguous replies cannot grant recording permission. Short responses and longer safety phrases use independent detection streams. During an unrecorded conversation a detected offer of private information triggers a fixed refusal and a timestamp. No transcript turn is written. A request to stop recording ends capture and the call. A request to stop calling also blocks the number.

The detector is experimental. Its word thresholds and timing windows have not been calibrated with spoken replies, interruptions, background noise or telephone codecs. Keep live calling disabled while these checks and the Windows carrier trial are outstanding.

### Carrier permission and audit

Saving a phone line keeps its credentials in the operating system keychain. Its host starts disabled. Allowing that host and approving an individual plan are separate decisions. The native call path binds a prepared plan to the saved line. Replacing a line invalidates the old selection even if the new line uses the same server.

Before signalling, a carrier must pass the workspace, setup, offline and host checks. The native log distinguishes registration from a call. It stores the carrier hostname, request time, reason, result and elapsed milliseconds. A blocked request has a reason and no duration. Settings displays a dash where byte counts are unavailable. The log and its export omit telephone numbers, keychain references, passwords, scripts, speech and transcripts.

The carrier driver is still pending. It must recheck permission and the deadline before signalling and on a timer independent of audio, disconnect on an error and close the audit entry on hang-up. No registration or test call is available in this build.
