# 07 · Landing page

Design: Figma node `17:2`, export `design/screens/landing-page.png` (1440 wide). Built in M9, published with GitHub Pages from the `site/` folder once Decision D2 allows a public repo.

## Build

- Plain static site in `site/`: one `index.html`, one `styles.css` generated from `design/tokens.json`, the IBM Plex font files served from the same folder, PNG or WebP screens. No framework, no analytics, no third-party requests of any kind (no CDN fonts, no embeds). It should pass the same "no outside requests" rule as the app.
- Width: content column 1200 px inside a 1440 frame (120 px side padding). Below 1100 px the three-column rows stack and product screens scale to the column width. Below 640 px the nav collapses to the wordmark and the Download button.
- Light theme only for the first release; honour `prefers-color-scheme` later using the dark token values.
- Product screens are real exports from the app (replace the Figma exports with screenshots of the built app before publishing). Each sits on the page ground with a 1 px border and the `window` shadow. Nothing decorative: no gradients, illustrations or icons beyond the check marks in the fact pills.
- No italics. Sentence case. The small caps meta line above each heading uses IBM Plex Mono.

## Sections and copy

1. **Nav.** Wordmark; What it does, Calls, Pilot, Privacy, Sources; GitHub; Download.
2. **Hero.** Meta: "Open source · runs on your computer · no account". Heading: "Check what companies say against what they file." Paragraph: "Nikti is a desktop workbench for analysts. It watches your holdings, sets every claim beside its source, and writes reports where each number opens its page. Your files, questions and recordings stay on your machine." Buttons: Download for Windows, View on GitHub. Note: "Also for macOS and Linux". One large screen: the thread with evidence.
3. **What it does** (three columns). Watch: a short list of what changed. Verify: every claim beside its source. Report: memos that show their work.
4. **Claims.** "Numbers come from the filing, never from the model." Pills: 14 fixed checks; Every verdict has a page; Gaps are named, not papered over. Screen: Claims ledger.
5. **Calls.** "It can pick up the phone. You approve every call." Pills: Says it is an AI, every time; Turns down inside information; Listens to webcasts with no bot in the room. Screen: Live call.
6. **Pilot.** "Say what to fetch. Watch it do it." Pills: Stops when you move the mouse; Never reads a password field; Cannot pay, trade or send messages. Screen: Pilot.
7. **Privacy.** "No account. No server. A log of every request." Pills: Works fully offline; No telemetry; Open source. Screen: Settings, This device.
8. **Sources.** "Public data, no keys to buy." Three lists: works out of the box; with a free key of your own; with the model you already run.
9. **Questions.** Graphics card, calls without me, what it sends, investment advice.
10. **Closing.** "Put a second pair of eyes on every number." Download and GitHub buttons.
11. **Footer.** Wordmark; "Open source. No warranty. Not investment advice."; Docs, Releases, Licence, tanziro.com.

Full paragraph copy is in the Figma frame; copy it from there rather than rewriting it.

## Claims the page must be able to back up at launch

Do not publish a line the build cannot support. Before release, check each of these against the app and edit the page if one is not true yet:

- "14 fixed checks" (count the registered checks).
- "Works fully offline" (the offline test from M6 passes).
- "No telemetry" (the egress test from M6 passes; no updater pings).
- "Says it is an AI, every time" and "Turns down inside information" (the M7 call tests pass). If M7 part C is not shipped, change the Calls section to describe listening and note-taking only.
- "Never reads a password field" and "Cannot pay, trade or send messages" (the M8 tests pass). If Pilot ships as experimental, label it so on the page.
- "Also for macOS and Linux" only if those builds exist.
- The phrase "in the mould of Skydive" names another company's product. Keep it factual and do not use their logo or imagery. If in doubt, say "a voice and screen agent" and drop the name.

## Other pages

- `site/docs/` can hold short user docs later (set-up, sources and keys, calls and consent, Pilot permissions). Not required for M9.
- A licence page that links to `LICENSE` and `THIRD-PARTY-NOTICES.md`.
