# 08 · Names

## The name is Nikti

The owner chose **Nikti** on 25 Dec 2026 (Decision D1). Nikti is Bengali নিক্তি, the goldsmith's fine balance for weighing gold and silver exactly. Tagline in use: "A fine balance for financial claims."

Identifiers (full list in the rename map in `04-strip-list.md`): product `Nikti`, repo `tanzir71/nikti`, npm and Cargo package `nikti`, lib crate `nikti_lib`, bundle identifier `com.tanziro.nikti`, env prefix `NIKTI_`, link scheme `nikti://evidence`.

Recheck on the day it was chosen:

- npm, crates.io and PyPI: no package named `nikti` (all three returned "not found").
- Web search for the bare name and for the name with "app" and "software": no product called Nikti came up. The nearest results were unrelated (Nikiti, a village in Greece; Nikto, a web-server scanner and a fictional species).
- The owner's GitHub account has no repository named `nikti`.
- From the first screen, not rechecked: the GitHub handle `nikti` belongs to someone else, so the repo lives under `tanzir71`; nikti.com (registered 2018) is listed for sale on a brand-name marketplace; nikti.app and nikti.ai were registered in 2026 and nikti.app forwards to an unrelated site; nikti.dev and getnikti.com were unregistered.

This is a clash check, not trademark clearance: no trademark register was searched. M9-T1 repeats the check before any public release.

## The earlier working name is retired

"Fin Desk" / "Findesk" is generic and identical to FinDesk, an AI accounting and tax platform. It must not appear in code, file names, identifiers or copy. Two places still carry it and neither matters to the build: the local folder `D:\claude-upgrade-26\fin-desk` and the title of the Figma file.

## How the shortlist was screened

Screened on 25 Dec 2026 against existing products, GitHub, crates.io, npm and the obvious domains. Figma page "Names" (node `19:367`) shows the shortlist as wordmarks, with Nikti marked as chosen.

## Shortlist

| # | Name | Meaning | Tagline | Repo | Registries | Clash found |
|---|---|---|---|---|---|---|
| 1 | **Nikti** | Bengali নিক্তি: the goldsmith's fine balance for weighing gold and silver exactly | A fine balance for financial claims. | `nikti` | crates.io and npm free | None |
| 2 | **Prill** | The bead of true metal an assay leaves behind | Keep what survives the assay. | `prill` | Both free | A lab-software app of the same name, unrelated field |
| 3 | **Reeve** | The manor official who kept watch and answered for the accounts | Keeps watch and answers for every figure. | `reeve` (package `reeve-desk`) | Both taken by tiny packages | A landlord repair service |
| 4 | **Perpend** | An old verb for weighing something carefully; also a mason's stone | Weigh every claim before it goes in the report. | `perpend` | Both free | Parked domains only |
| 5 | **Benchstone** | Workbench plus touchstone | Test the claim, cite the source. | `benchstone` | Both free | benchstone.app was registered on 22 Dec 2026 by an unknown party |
| Reserve | **Nirikh** | Bengali নিরিখ: the going rate, and the standard a thing is judged by | Judge every claim by the evidence. | `nirikh` | Both free; GitHub handle free | None. The final "kh" may not suit every ear |

Nikti was the first pick and is the one chosen: short, a real craft instrument, tied directly to weighing something precious against a standard, clear on every check, and it sits beside the owner's other Bengali-rooted names. Prill was the pick if an English word had been wanted.

Language cautions that still need a native check: Prill is also the trade word for fertiliser pellets; Perpend opens with "perp"; Nirikh's ending will be flattened to "k" by English speakers.

## Usable only with a modifier

| Name | Note |
|---|---|
| Assay | Best meaning of all, but three same-name launches in 2026, and Assay Desk, Assayer and Assaybench are all taken |
| Lodestone | A game-server tool and a small AI launch share it |
| Sextant | Lightest clash of the originals; the first syllable is the problem in Arabic- and Bengali-speaking settings |

## Ruled out

Touchstone (registered investment-services marks), Hallmark (cards and an insurer), Winnow (a core Rust crate likely to be in the app's own dependency tree), Fathom (an AI notetaker and a finance reporting product), Vouch (a licensed insurer), Docket (a funded AI company), Tally (accounting software), Tare (a fintech trades as Tare), Plinth (due-diligence software; hard to say), Cairn (crowded with AI and developer tools), Gauge (a test framework and a top npm package), Attestry (already an AI verification product), Citera (two live products, one on AI citations), Proofmark (a finance-verification app), Ballast (four 2026 launches, one in investing), Scrip (rewards infrastructure; reads as a typo), Lode (an analysis platform and a nicotine brand).

Also screened and rejected because a live product uses the name: Adduce, Avouch, Scruple, Assize, Bursar, Taffrail, Tarebook, Mohor, Fettle, Shelfmark, Kula, Hone, Quern, Loupe, Poise, Signet, Whetstone, Mintmark, Countermark, Proofhouse, Vernier, Binnacle, Steelyard, Counterfoil, Trammel, Pyx, Gage, Agate, Cupel, Kerf, Stet. Clear but weaker reserves: Trutine, Etalon, Nojor, Basanite, Nikhad, Khati.

## Facts that hold for every name

- Every exact GitHub handle is taken except `nirikh`, so the repo sits under the owner's account.
- Every .com is registered, and most .dev, .app and .ai too. GitHub Pages is the realistic home.
- GitHub was checked through mirrors and a code-search index that misses small repositories. The owner's own account was checked for `nikti` only.

## What any later rename would touch

The rename map in `04-strip-list.md`, `src-tauri/src/brand.rs`, `src/brand.ts`, `tauri.conf.json` (product name, identifier, window title), `Cargo.toml`, `package.json`, the icon, the repo name, the landing page, and the env prefix. Changing the bundle identifier or database file names after anyone has installed a build needs a migration; do it before the first release.
