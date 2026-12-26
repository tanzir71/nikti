# M4 · Library and reports

**Outcome.** Files explain themselves on the shelf (one figure and one sentence each), new files arrive through watched folders, and reports export with a receipt and an evidence bundle.

**Read first.** `01-product.md` (Library, Reports), `design/screens/05-library.png`, `07-report.png`. In the source: `index/` (ingest, search), `runtime/` PDF, DOCX, OCR and workbook import, `documents/` (blueprints, planner, composer, jobs), `skills/render/`, `runtime/receipt.rs`, `views/sources-view.tsx`, `workbench/outputs-segment.tsx`, `documents/create-report-dialog.tsx`.

## Tasks

- **M4-T1 File insights.** New module `insights/` and table `file_insights`. On import, pick the lead figure and write one sentence for each document, tied to a page. Deterministic path first: the largest year-on-year change among extracted standard-model facts, or the first headline figure in the first pages. With a model: the model proposes sentence text with placeholders; Rust inserts the figure. **Rule:** if the figure does not appear on the cited page, drop the insight. Generate once, store, never on hover.
- **M4-T2 Library Explore.** Sub bar (Explore, Files, Sources; search field; order Biggest change, Newest, Most opened). Left filters: Collection with counts, Company with freshness (current, due, late). Groups by company: name, counts, "n new", a one-line summary, five file cards and a "+n more" card. File card: figure, sentence (four lines at most), title strip tinted by kind (filing dark, call or transcript accent, other grey). Click opens the reader.
- **M4-T3 Reader.** Insight list on the left, PDF on the right opened at the cited page with the passage marked, thumbnails for cited pages. Reuse the existing PDF preview.
- **M4-T4 Ask the library.** The search field accepts a question; answer with a set of files and their cited pages; when the figure is not in the library, say so and offer "Fetch from an enabled source" or "Add to a call plan". Reuse `library_search` (it has no IPC wrapper today; add one).
- **M4-T5 Files view.** Plain table: name, company, kind, period, source (upload, watched folder, public source, call, Pilot, workflow), added, version. Duplicates detected by SHA-256 open the existing file. Newer versions stack under one row.
- **M4-T6 Watched folders.** `watch_folder_add/remove/list`, a file watcher, background import with a receipt (what was added, updated, held for review, with undo for 30 days). When the app is unsure which company a file belongs to, ask once in Activity; never block the import.
- **M4-T7 Freshness.** Per company: current, expected, due or late, from the last period end plus the company's usual reporting lag. Show in Library filters, the company page strip and the Desk watchlist card. A gap prompt appears where a missing period belongs.
- **M4-T8 Cross-platform OCR.** Keep Windows native OCR. Add PP-OCR ONNX models through `ort` as an optional download for macOS and Linux (and as a second engine on Windows), stored in the workspace, licence shown on download. If `ort` versions conflict with other crates, isolate OCR in its own small crate.
- **M4-T9 Report screen.** Three columns: outline with ready, partial and stub marks and a legend; the document on a paper surface in IBM Plex Serif with `Cite` markers; the "Before you export" panel. Partial sections show what is missing and offer the unlock action or "Leave out".
- **M4-T10 Before you export.** Counts from the composer: figures traced (must equal figures present), statements from a person (listed), model-written numbers (assert zero; fail the export if not). Sources list with hash prefixes. Receipt hash with a one-line explanation.
- **M4-T11 Evidence bundle.** `export_evidence_bundle(artifact_id, path)`: a folder or zip with the output files, a `sources/` folder of the cited documents or their fetch records, `run.json` (steps, checks, model and prompt versions) and `receipt.json`. `VERIFY` works on an unpacked bundle.
- **M4-T12 Formats and versions.** Keep PDF, DOCX, XLSX, PPTX, Markdown. Version dropdown, paragraph diff, refine and re-render as today, restyled.

## Milestone checks

1. Import ten mixed files: each gets an insight or a stated reason for none; no insight cites a page that lacks its figure (test this).
2. Drop a file in a watched folder with the app open and with it closed then reopened: both are imported once, with a receipt.
3. Export the sample memo; unpack the bundle on another path; `VERIFY` passes; change one byte of the PDF; `VERIFY` fails.
4. An attempt to export with a model-written number is refused (unit test).
5. Compare with the two screens in both themes. Push.
