# M1 · Shell and design system

**Outcome.** The app looks like the Figma file's shell in light and dark: tokens, bundled fonts, the new sidebar, the top bar with the Pilot button, restyled primitives. No new features yet; existing screens keep working inside the new shell.

**Read first.** `02-design.md`, `design/tokens.json`, `design/screens/component-sidebar.png`, `components-base.png`, `01-desk.png`, `02b-thread-and-evidence-dark.png`.

## Tasks

- **M1-T1 Tokens.** Add an xtask (or a small Node script run by `just tokens`) that turns `design/tokens.json` into `src/styles/tokens.css`: CSS variables under `:root` for light and under `[data-theme="dark"]` for dark, plus type classes. Delete the old generated tokens. Check: changing one value in the JSON and re-running changes the CSS; no hex literal remains in `tokens.css` that is not in the JSON.
- **M1-T2 Fonts.** Bundle IBM Plex Sans, Mono and Serif (woff2, OFL text alongside) under `src/assets/fonts/`, declare `@font-face`, keep CSP `font-src 'self'`. Check: with no Plex fonts installed on the system, the app still renders Plex (inspect computed font in the WebView dev tools).
- **M1-T3 Replace `styles.css` literals.** Move every colour, radius and font size to tokens. The file has about 1,000 colour literals; work screen by screen and delete dead rules as you go. Check: `grep -cE '#[0-9a-fA-F]{3,8}\b' src/styles.css src/**/*.css` is 0 outside `tokens.css`.
- **M1-T4 Theme switch.** Light, dark, system; stored in the UI store; applied by `data-theme` on `<html>`. Charts and the PDF viewer chrome follow the theme; exported documents keep their own print theme. Check: every existing screen is legible in both themes.
- **M1-T5 Primitives.** Restyle `src/ui` (Button, IconButton, Chip, CitationChip, Panel, SegmentedControl, Dialog, EmptyState, ChartFrame, DataTable, GapCard, InterpretationBar, ReceiptList, SourceBadge, Stepper) to the Figma components and add Tag, Kbd, Toggle, Checkbox, SearchInput, VerdictChip (four verdicts plus Live and Accent). Storybook stories for each in both themes. Check: `pnpm build-storybook` passes.
- **M1-T6 Split `app-shell.tsx`.** Move the shell, start screen, thread workspace, findings list and terminal history into `src/app/` and `src/modules/*`. Behaviour must not change. Check: `pnpm test` passes with only import-path edits in tests.
- **M1-T7 Sidebar.** Build the 232 px sidebar from `component-sidebar.png`: wordmark, collapse, find field (`Ctrl K` opens the existing command palette), New thread, nine nav rows with counts, Pinned and Recent threads, the "Stays on this device" card (model status from `inference_status`, public requests today from the egress summary), Activity, Settings. Nav rows for modules that do not exist yet route to a plain "Coming in M*x*" empty state. No account block.
- **M1-T8 Top bar.** 48 px: title, mono meta line, page actions slot, Pilot button (opens an "Experimental, arrives in M8" popover for now), notifications.
- **M1-T9 Window.** Default 1440 × 900, minimum 1060 × 680, remembered by the window-state plugin. Sidebar collapses to icons at narrow widths.
- **M1-T10 Tauri upgrade (optional).** If and only if everything above is green, move from Tauri 2.11.x to the current 2.13.x and re-run all checks. If anything breaks, revert and note it in `PROGRESS.md`.

## Milestone checks

1. Side-by-side with `01-desk.png` and `02b-thread-and-evidence-dark.png`, the shell, type, spacing and colours match. Differences in content are fine; differences in tokens are not.
2. `pnpm test`, `cargo test`, `pnpm build-storybook`, `just build` pass.
3. No remote font, script or style is requested by the WebView (check the network panel: it should be empty).
4. `scripts/verify-strip` prints nothing. Push.
