# Read scanned PDFs

Import a PDF from **Library**. When a PDF has no extracted text, the app tries the selected engine on this computer. The PDF stays in the workspace. Open the saved file and choose **Read scanned pages** or **Retry text recognition** to try again after installing a language or model pack. The retry applies to the open PDF only. It leaves the original pages intact.

Windows uses the native offline recognizer by default. Install an appropriate Windows OCR language pack if needed. The optional PP-OCR build adds a second engine on Windows and provides local recognition on macOS and Linux. In **Settings → Models → Text recognition**, check which engine is available. On Windows turn on **Use PP-OCR for new scans** after installing the pack.

## How to interpret a result

Open the cited page and check the digits, signs, decimal marks, currency and units. Recognition can misread a table or omit a character. Scores help filter unreliable text. They cannot certify a figure. The search index excludes OCR text below 0.75. The Library reader, Library search and file insights require at least 0.80. A PDF with existing searchable evidence cannot be reindexed by the retry button.

PP-OCR is intended for upright horizontal text. Rotated text, page skew, vertical or right-to-left writing, mixed text and scan pages, and crowded tables can need manual review. The app tracks a page and bounding box for each detected region. It caps the score at the weakest emitted digit or numeric punctuation score and applies a text quality check.

## Install a trusted pack

The optional runtime and publisher manifests are not bundled in this checkout. Confirm the publisher, licence and checksums through a trusted channel before installing. Anyone can supply a matching manifest and model. The checksum detects a change relative to that manifest.

| File | Requirements for this implementation | Limit |
| --- | --- | --- |
| `det.onnx` | DB text detector with dynamic image dimensions and one full-resolution probability map | 512 MiB |
| `rec.onnx` | Matching CTC line recognizer with dynamic width and one probability sequence | 512 MiB |
| `keys.txt` | Matching UTF-8 vocabulary, one token per line in class order. Class zero is blank. The graph may have an extra trailing space class. | 4 MiB |

- **Choose model folder** reads these three files and a local `sha256.json` object mapping each of the three exact names to its 64-character lowercase SHA-256 digest. This path works offline.
- **Review download manifest** opens a local `pp-ocr-pack.json`. Use the [version 1 manifest fields and URL rules](VOICE.md#download-from-a-reviewed-manifest) with exactly the three OCR file names above as the keys of `files`. Review all destinations, sizes, licences and hashes in the native confirmation. Cancelling there makes no request. Each approved transfer goes through the network gate and is logged. **Cancel download** stops the transfer.

The app stages the files, checks their digests and tries both graphs on a blank image before installing them under `models/pp-ocr` in the workspace. It leaves an existing pack in place.

## Build and packaging notes

Use the [optional runtime build](ONNX.md) to enable `pp-ocr` and bundle a reviewed CPU ONNX Runtime. The model installer never installs a native library. The app uses [ort dynamic initialization](https://github.com/pykeio/ort/blob/v2.0.0-rc.10/src/environment.rs) with telemetry disabled. Review the runtime and model licences before packaging.

Use self-contained float32 graphs with one input and one output. The detector takes planar BGR `[1,3,H,W]`, sides in multiples of 32 up to 1536 and returns `[1,1,H,W]`. The recognizer takes planar BGR `[1,3,48,W]` with padded width from 320 through 3072 and returns `[1,T,K]` probabilities. The preprocessing follows the [PaddleOCR detector](https://github.com/PaddlePaddle/PaddleOCR/blob/release/2.7/tools/infer/predict_det.py) and [recognizer](https://github.com/PaddlePaddle/PaddleOCR/blob/release/2.7/tools/infer/predict_rec.py) conventions. This implementation uses axis-aligned regions. Compare it with known scans before relying on a specific export.
