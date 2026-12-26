# Product name candidates: availability and clash screen (observed 25 December 2026)

Scope and method, so every status below can be read correctly:

- All checks were run against public endpoints on 25 December 2026. "Observed" means a page or registry answered that day. "Not verified" means it could not be checked. Nothing here is legal trademark clearance; it is a quick clash screen only.
- crates.io status comes from `https://crates.io/api/v1/crates/NAME` (same data as [crates.io/crates/NAME](https://crates.io/crates/assay)); npm status from `https://registry.npmjs.org/NAME/latest` and `https://api.npmjs.org/downloads/point/last-week/NAME` (same data as [npmjs.com/package/NAME](https://www.npmjs.com/package/assay)).
- Domain registration years come from RDAP via [rdap.org/domain/NAME.tld](https://rdap.org/domain/assay.com), backed by a DNS name-server lookup at [dns.google](https://dns.google/resolve?name=assay.dev&type=NS). "reg" = delegated in DNS but the year was not read. "none" = RDAP not-found and no DNS record (unregistered at check time; for gethallmark.com only the RDAP answer was read). For `.sh`, RDAP answered not-found for every name, including delegated ones, so `.sh` is DNS-only: "reg" or "no DNS (registration not verified)".
- Domain holders were read by fetching each home page and noting its title; holders that did not answer are "no response".
- github.com and api.github.com were not reachable from the research workspace. GitHub handles were checked through the [ungh.cc](https://ungh.cc/users/assay) mirror of the GitHub API and [repos.ecosyste.ms](https://repos.ecosyste.ms/api/v1/hosts/GitHub/owners/assay); same-name repositories were checked through Sourcegraph's public index (exact repository-name match, sorted by stars), which does not include every small repository. Star counts for named repositories come from ungh.cc.
- Product Hunt checks used name search; the tool itself warns its result set is limited and not exhaustive.

## For each candidate: existing products, companies or projects with the same or a confusingly similar name

### Takeaway
Of the 20 candidates, 17 collide with a prominent or same-field namesake, and none is fully clear; only Assay, Sextant and Lodestone have nothing but small or unrelated namesakes. The two coinages (Attestry, Citera) are already live products, and the working name has an identical AI-finance namesake in Ukraine.

### Cited Findings

Master table (all rows observed 25 Dec 2026; tiers explained in the ranking section).

| # | Name | Main clash observed | GitHub handle / top same-name repo | crates.io / npm | Domains: com · dev · app · ai · sh · get-.com | Tier |
|---|---|---|---|---|---|---|
| 1 | Assay | Three 2026 Product Hunt launches with this exact name (AI voice call screening, AI-agent knowledge prep, AI-agent skill verifier); AssayDesk, Assay Desk, Assayer, Assayr nearby | org `assay`, dormant / none in index | crate taken (82,830 downloads, last update 2022) / npm taken (6 per week) | 2000 · reg · 2026 for sale · 2019 for sale · reg · 2026 | 2 |
| 2 | Touchstone | Touchstone Investments mutual funds, with registered marks in investment services | user / none in index | crate taken / npm taken | 1994 · 2026 · 2018 · reg · reg · 2026 reseller | 3 |
| 3 | Hallmark | Hallmark Cards; Hallmark Financial Services (insurer); a 72k-star AI design skill repo | user / Nutlope/hallmark ★72,487 | crate taken / npm taken (1,317 per week) | 1994 · 2020 · 2018 · 2023 for sale · no DNS · none | 3 |
| 4 | Winnow | The `winnow` Rust parser crate (1.43 billion downloads); Winnow AI food-waste company | taken / winnow-rs/winnow ★1,000 | crate taken / npm taken | 1998 · 2019 · 2018 · reg · no DNS · 2025 | 3 |
| 5 | Fathom | Fathom AI notetaker; Fathom financial reporting and forecasting software; Fathom Analytics | user / usefathom/fathom ★8,037 | crate taken / npm taken | 1995 · 2019 · 2018 · 2017 · reg · reg | 3 |
| 6 | Vouch | Vouch Insurance (licensed carrier for startups); mitchellh/vouch trust system | org / mitchellh/vouch ★5,250 | crate taken / npm taken | 1996 · reg · reg · 2018 · reg · 2016 reseller | 3 |
| 7 | Docket | DocketAI (AI sales engineer, $15M Series A) | taken / netvarun/docket ★708 | crate taken / npm taken | 1996 · 2024 · 2018 · reg · reg · 2018 | 3 |
| 8 | Tally | Tally Solutions accounting software (TallyPrime); an agent tool that classifies bank transactions | user / davidfowl/tally ★1,174 | crate taken / npm taken | 1995 · 2025 · 2018 · 2021 for sale · reg · 2012 | 3 |
| 9 | Tare | tare.ai credit marketplace (fintech); Claude Code usage-audit repo; two 2026 Product Hunt apps | user / kelviq/tare ★303 | crate taken (2026) / npm taken | 1998 · 2026 · 2025 · 2025 · reg · 2026 | 3 |
| 10 | Plinth | Plinth (UK grant-management software with AI due diligence); local-LLM Windows app; AI Java toolkit | user / jabrena/plinth ★471 | crate taken (2026) / npm taken | 1999 for sale · 2020 · 2018 · not verified · reg · 2024 | 3 |
| 11 | Sextant | Two small 2026 Product Hunt launches (chart widgets; App Store keyword tool) | taken / mattpocock/sextant ★178 | crate taken / npm taken | 1997 · 2026 · 2022 · 2023 · reg · 2025 | 2 |
| 12 | Cairn | AI state-space search engine repo; background coding-agent system; deploy tool at cairn.dev; hiking app | org / oritera/Cairn ★7,685 | crate taken (2026) / npm taken | 1995 · 2023 · 2018 · 2020 · reg · 2013 | 3 |
| 13 | Gauge | Gauge test-automation framework (ThoughtWorks); npm `gauge` at 19.7M downloads a week; Gauge (YC) | user / getgauge/gauge ★3,202 | crate taken / npm taken | 1996 · 2021 · 2024 · 2017 · reg · 2016 | 3 |
| 14 | Attestry | A live "Attestry" AI compliance-verification platform in private beta | org `Attestry` / none | free / free | 2025 · 2026 · 2026 · 2026 · no DNS · 2026 | 3 |
| 15 | Citera | Citera building-energy reporting software; Citera AEO (how often AI engines cite a business) | org `CITERA` (university club) / none | free / free | 2002 · 2026 · 2026 · 2023 · no DNS · 2025 | 3 |
| 16 | Proofmark | proofmark.app (private checks of a person's finances); PII tool; Shopify feedback tool; App Store app | taken / none | crate taken (Dec 2026) / npm taken | 1996 · 2026 · 2026 · not verified · no DNS · reg | 3 |
| 17 | Ballast | Four 2026 Product Hunt launches, one a savings and investing app; macOS audio utility repo | taken / jamsinclair/ballast ★467 | crate taken / npm placeholder | 1995 · 2022 · 2025 · 2024 · reg · 2024 reseller | 3 |
| 18 | Scrip | scrip.dev rewards infrastructure built on a double-entry ledger; a 2026 iOS app; older scrip.ai tool | taken / none | free / npm taken | 1999 · 2025 · 2025 · 2023 for sale · reg · 2022 | 3 |
| 19 | Fin Desk / Findesk | FinDesk, an AI accounting and tax platform in Ukraine (findesk.ai redirects to it) | `findesk` taken, `fin-desk` free / none | free / free (both spellings) | findesk: 1999 · none · 2018 · 2025 · no DNS · 2026; fin-desk: 2012 · none · none · none | 3 |
| 20a | Lodestone | Minecraft server-hosting tool; a small 2026 AI launch; lodestone.com now Beazley Security | user / Lodestone-Team/lodestone ★1,315 | crate taken (game-site scraper) / npm taken | 2003 · 2021 · 2021 · 2021 · no DNS · 2025 | 2 |
| 20b | Lode | lode.ai intelligence monitoring and analysis platform; Lode nicotine pouches | user (a person named Lode) / small | crate taken / npm taken | 1997 · 2019 · reg · reg · reg · 2024 | 3 |

Evidence behind the clash column:

- Assay: Product Hunt lists three separate 2026 products called Assay: a voice-agent call screener launched 9 Sept 2026 (7 points), an enterprise-knowledge tool launched 20 Aug 2026, and an open-source verifier for AI agent skills launched 17 Nov 2026 — [Product Hunt: assay-3](https://www.producthunt.com/products/assay-3), [assay-2](https://www.producthunt.com/products/assay-2), [assay-4](https://www.producthunt.com/products/assay-4). A compliance-evidence tool named Assayr launched 1 Dec 2026 — [Product Hunt: assayr](https://www.producthunt.com/products/assayr).
- Assay with "Desk": an EU MiCA crypto-register explorer already trades as AssayDesk — [assaydesk.app](https://assaydesk.app/); a gold and silver melt-value calculator site uses "Assay Desk" — [getassaydesk.com](https://getassaydesk.com/). An AI code-readiness reviewer uses Assayer — [assayer.dev](https://assayer.dev/).
- Touchstone: Justia lists TOUCHSTONE, TOUCHSTONE INVESTMENTS and TOUCHSTONE FUNDS marks held by Touchstone Advisors — [Justia owner page](https://trademark.justia.com/owners/touchstone-advisors-inc-678560), [TOUCHSTONE INVESTMENTS record](https://trademarks.justia.com/775/18/touchstone-77518593.html); the fund family's pages are hosted on Western & Southern's site — [westernsouthern.com/touchstone](https://westernsouthern.com/touchstone).
- Hallmark: hallmark.com is Hallmark Cards — [hallmark.com](https://www.hallmark.com/); Hallmark Financial Services is an SEC-filing company — [SEC 8-K](https://www.sec.gov/Archives/edgar/data/819913/000155837023015000/hall-20230814xex99d1.htm); Justia lists marks under Hallmark Insurance Company — [Justia](https://trademark.justia.com/owners/hallmark-insurance-company-inc-154380); the Nutlope/hallmark repository holds 72,487 stars — [ungh.cc mirror](https://ungh.cc/repos/Nutlope/hallmark).
- Winnow: the crate shows 1,427,579,699 downloads — [crates.io/crates/winnow](https://crates.io/crates/winnow); winnow.ai resolves to the Winnow food-waste AI company — [winnowsolutions.com](https://www.winnowsolutions.com/).
- Fathom: fathom.ai is the AI notetaker — [fathom.ai](https://www.fathom.ai/), which raised a $17M Series A in Sept 2024 — [TechCrunch](https://techcrunch.com/2024/09/19/ai-notetaker-fathom-raises-17m); fathom.com redirects to financial reporting, forecasting and consolidation software — [fathomhq.com](https://www.fathomhq.com/).
- Vouch: the insurer raised $90M and became a licensed carrier — [vouch.us blog](https://www.vouch.us/blog/vouch-raises-90-million-in-new-funding-and-launches-insurance-carrier); mitchellh/vouch holds about 5,250 stars — [ungh.cc mirror](https://ungh.cc/repos/mitchellh/vouch).
- Docket: DocketAI raised a $15M Series A for AI sales engineers — [TechCrunch](https://techcrunch.com/2024/07/25/zoominfo-alum-raises-15m-for-startup-that-builds-ai-sales-engineers).
- Tally: Tally Solutions sells accounting software under the Tally name — [tallysolutions.com](https://tallysolutions.com/accounting-software/); davidfowl/tally (agents classifying bank transactions) holds 1,174 stars — [ungh.cc mirror](https://ungh.cc/repos/davidfowl/tally).
- Tare: tare.ai presents a credit marketplace named Tare — [tare.ai](https://tare.ai/); kelviq/tare (Claude Code usage audit) holds 303 stars — [ungh.cc mirror](https://ungh.cc/repos/kelviq/tare); two apps named Tare launched in April 2026 — [Product Hunt: tare](https://www.producthunt.com/products/tare), [tare-2](https://www.producthunt.com/products/tare-2).
- Plinth: plinth.org.uk sells software to charities, grantmakers and local authorities, with an AI grant-management and due-diligence feature page — [plinth.org.uk](https://www.plinth.org.uk/), [feature page](https://www.plinth.org.uk/features/ai-grant-management); plinth.dev is an email and website builder for contractors — [plinth.dev](https://plinth.dev/); jabrena/plinth holds 471 stars — [ungh.cc mirror](https://ungh.cc/repos/jabrena/plinth).
- Sextant: two products named Sextant launched in 2026, chart widgets (9 points) and an App Store search tool (3 points) — [Product Hunt: sextant](https://www.producthunt.com/products/sextant), [sextant-2](https://www.producthunt.com/products/sextant-2).
- Cairn: oritera/Cairn holds 7,685 stars — [ungh.cc mirror](https://ungh.cc/repos/oritera/Cairn); cairn.dev is a container deploy tool — [cairn.dev](https://cairn.dev/); cairn.app forwards to the Cairn hiking safety app — [cairnme.com](https://www.cairnme.com/).
- Gauge: the test-automation framework came from ThoughtWorks — [Wikipedia](https://en.wikipedia.org/wiki/Gauge_(software)); Y Combinator lists a company named Gauge — [YC](https://www.ycombinator.com/companies/gauge/jobs/ufnxGYP-founding-customer-strategy), and Dealroom reports a $500k seed for a Gauge that tracks how AI agents pick software (whether these are one company was not verified) — [Dealroom](https://dealroom.co/news/174775-gauge-raises-500k-seed-to-track-how-ai-agents-pick-software/); gauge.ai is a feedback platform — [gauge.ai](https://gauge.ai/).
- Attestry: attestry.ai and attestry.app both show an AI compliance-verification platform in private beta — [attestry.ai](https://attestry.ai/); getattestry.com calls the same brand a compliance operating system — [getattestry.com](https://getattestry.com/); a GetApp listing exists — [GetApp](https://www.getapp.co.uk/software/2393821/attestry).
- Citera: getcitera.com (and citera.ai) sell building-energy management and emissions reporting — [getcitera.com](https://www.getcitera.com/); citera.app measures how often AI search engines cite a local business — [citera.app](https://www.citera.app/).
- Proofmark: proofmark.app offers private verification of a person's finances — [proofmark.app](https://proofmark.app/); proofmark.dev masks personal data in dev databases — [proofmark.dev](https://proofmark.dev/); getproofmark.com is a Shopify theme feedback tool — [getproofmark.com](https://getproofmark.com/); an App Store app carries the name — [App Store](https://apps.apple.com/gb/app/proofmark/id6752626539).
- Ballast: four products named Ballast launched in 2026, including a savings and investing app on 21 Nov 2026 — [Product Hunt: ballast-3](https://www.producthunt.com/products/ballast-3), [ballast-5](https://www.producthunt.com/products/ballast-5), [ballast](https://www.producthunt.com/products/ballast), [ballast-2](https://www.producthunt.com/products/ballast-2).
- Scrip: scrip.dev sells API-first rewards and loyalty infrastructure on a double-entry ledger — [scrip.dev](https://scrip.dev/); an iOS app named Scrip launched 1 July 2026 — [Product Hunt: scrip](https://www.producthunt.com/products/scrip).
- Fin Desk / Findesk: findesk.ai forwards to a Ukrainian AI platform for accounting and taxes called FinDesk — [findesk.ua](https://findesk.ua/).
- Lodestone: lodestone.com forwards to Beazley Security — [beazley.security](https://beazley.security/); Lodestone-Team/lodestone holds 1,315 stars — [ungh.cc mirror](https://ungh.cc/repos/Lodestone-Team/lodestone); a serverless AI-calls tool named Lodestone launched 27 Nov 2026 with 2 points — [Product Hunt: lodestone](https://www.producthunt.com/products/lodestone).
- Lode: lode.ai is the login for an intelligence monitoring and analysis platform — [app.lode.ai](https://app.lode.ai/login?from=%2F); getlode.com sells Lode nicotine pouches — [getlode.com](https://www.getlode.com/).

### Inferences
- High clash (finance, AI or developer tooling, same name): Touchstone, Hallmark, Winnow, Fathom, Vouch, Docket, Tally, Tare, Plinth, Cairn, Gauge, Attestry, Citera, Proofmark, Ballast, Scrip, Findesk, Lode. Low or unrelated clash: Sextant, Lodestone. Crowded but all small: Assay.
- Winnow is a special problem for a Rust and Tauri project: the crate of that name is so widely depended on that it will very likely sit in the app's own dependency tree.
- "Assay" has become a fashionable metaphor for AI verification in 2026, which is why its modifiers (Desk, -er, -r) are going fast.

### Gaps
- Funding, user counts and legal status of the small namesakes (tare.ai, scrip.dev, Attestry, the Product Hunt launches) were not verified.
- Tally.so (form builder) and the wider list of legal "docket" products were not checked in this session.
- Sourcegraph's index misses low-star repositories, so "none in index" does not prove no same-name repository exists.

## For each: GitHub organisation or user, popular repositories, crates.io and npm

### Takeaway
Every exact GitHub handle is taken except `fin-desk` (and, among the new proposals, `nirikh`), so the repository will have to live under the owner's own account or a suffixed organisation. On the registries only Attestry, Citera, Findesk and Fin-desk are free on both crates.io and npm; Scrip is free on crates.io only.

### Cited Findings
- GitHub handles for all 21 original spellings returned "exists" through the mirror, apart from `fin-desk`, which returned not-found (observed) — [ungh.cc/users/fin-desk](https://ungh.cc/users/fin-desk), compare [ungh.cc/users/assay](https://ungh.cc/users/assay).
- Account types where the second mirror had a record: organisations at assay (1 repo), vouch (3 repos), cairn, attestry and citera; personal users at touchstone, hallmark, fathom, tally, tare, plinth, gauge, lodestone and lode (observed) — [repos.ecosyste.ms owners API](https://repos.ecosyste.ms/api/v1/hosts/GitHub/owners/assay).
- Most-starred same-name repositories found: Nutlope/hallmark 72,487; usefathom/fathom 8,037; oritera/Cairn 7,685; mitchellh/vouch 5,250; getgauge/gauge 3,202; Lodestone-Team/lodestone 1,315; davidfowl/tally 1,174; winnow-rs/winnow 1,000; netvarun/docket 708; jabrena/plinth 471; jamsinclair/ballast 467; kelviq/tare 303; mattpocock/sextant 178 (observed) — [Sourcegraph search API](https://sourcegraph.com/search?q=repo:%5Egithub%5C.com/%5B%5E/%5D%2B/winnow%24), star counts via [ungh.cc](https://ungh.cc/repos/getgauge/gauge).
- No same-name repository appeared in the index for assay, touchstone, attestry, citera, proofmark, scrip, findesk or fin-desk (observed, index not exhaustive) — [Sourcegraph](https://sourcegraph.com/search).
- crates.io: taken for assay, touchstone, hallmark, winnow, fathom, vouch, docket, tally, tare, plinth, sextant, cairn, gauge, proofmark, ballast, lodestone, lode; free for attestry, citera, scrip, findesk, fin-desk (observed) — [crates.io/crates/assay](https://crates.io/crates/assay), [crates.io/crates/winnow](https://crates.io/crates/winnow).
- npm: taken for every original name except attestry, citera, findesk and fin-desk; `gauge` alone draws 19,749,209 downloads a week (observed) — [npmjs.com/package/gauge](https://www.npmjs.com/package/gauge).
- Several crates on these names are recent and little used, judged by last-update date and download count: tare (July 2026, 62 downloads), plinth (June 2026, 28), cairn (Jan 2026, 267), proofmark (22 Dec 2026, 2), hallmark (20 Dec 2026, 232) (observed) — [crates.io/crates/proofmark](https://crates.io/crates/proofmark).

### Inferences
- A taken crate or npm name matters little for a Tauri desktop app that is not published to those registries; the package can be named `NAME-app` or `NAME-desk`. It matters for Winnow and Gauge, where the registry name is a famous dependency.
- Because handles are gone everywhere, handle availability does not separate the candidates; same-field product clashes do.

### Gaps
- Whether a repository of the chosen name already exists under the owner's own GitHub account was not checked.
- GitHub's own search could not be used (not reachable; the fetch service was rate-limited for github.com), so low-star same-name repositories are not verified.

## For each: who holds the obvious domains

### Takeaway
Every candidate's .com is registered, and so is almost every .dev, .app, .ai and get-.com; many were registered in 2025 or 2026. Free slots among the originals exist only for the working name and for a few `.sh` and `get-` addresses, so a GitHub Pages address is the realistic home.

### Cited Findings
- Registration status and years for all six domain patterns are in the master table above (observed) — [rdap.org](https://rdap.org/domain/assay.com), [dns.google](https://dns.google/resolve?name=assay.sh&type=NS).
- Unregistered at check time (RDAP not-found and no DNS): gethallmark.com, findesk.dev, fin-desk.dev, fin-desk.app, fin-desk.ai (observed) — [rdap.org/domain/findesk.dev](https://rdap.org/domain/findesk.dev).
- No DNS delegation on `.sh` (registration not verified): hallmark, winnow, attestry, citera, proofmark, findesk, fin-desk, lodestone (observed) — [dns.google](https://dns.google/resolve?name=lodestone.sh&type=NS).
- Parked or for sale: assay.app and hallmark.ai and tally.ai (Spaceship sale pages) — [assay.app](https://assay.app/), [hallmark.ai](https://hallmark.ai/), [tally.ai](https://tally.ai/); assay.ai, scrip.ai and plinth.com forward to a domain marketplace (observed) — [atom.com](https://www.atom.com/name/Plinth).
- Holders that identify a live namesake: fathom.com, fathom.ai, winnow.ai, tare.ai, tare.com (a scales company), cairn.dev, cairn.app, plinth.dev, gauge.ai, attestry.ai, getattestry.com, getcitera.com, citera.app, proofmark.app, proofmark.dev, getproofmark.com, scrip.dev, findesk.ai, lodestone.com, lode.ai, getlode.com, ballast.com, ballast.dev (observed) — [tare.com](https://tare.com/), [ballast.dev](https://ballast.dev/), [touchstone.com](https://touchstone.com/).
- Coinages were registered recently: attestry.com in 2025 and its .dev, .app, .ai and get- forms in 2026; citera.dev and citera.app in 2026 (observed) — [rdap.org/domain/attestry.ai](https://rdap.org/domain/attestry.ai).

### Inferences
- Since no candidate offers a clean .com, the domain test should be "is a workable secondary address free", and the product can ship on GitHub Pages without one.
- Registration dates clustered in 2025 and 2026 show these words are being claimed quickly by AI-era projects.

### Gaps
- Registrant identities are redacted in RDAP; holders are known only where a site answered.
- Sites that gave no response (for example assay.com, sextant.com, tally.com, docket.com, vouch.com, findesk.com) are registered but their holders are not verified.
- "none" reflects one moment; a domain can be registered at any time.

## For each: obvious registered-trademark holders in software or financial services

### Takeaway
A quick search surfaces clear trademark holders for Touchstone (investment services), Hallmark (cards and insurance), Tally (accounting software) and a PROOFMARK record; the rest surfaced no obvious holder in a quick search. This is a clash screen, not a legal clearance.

### Cited Findings
- Touchstone: multiple US records for TOUCHSTONE, TOUCHSTONE INVESTMENTS and TOUCHSTONE FUNDS under Touchstone Advisors — [Justia](https://trademark.justia.com/owners/touchstone-advisors-inc-678560), [record](https://trademarks.justia.com/764/69/touchstone-76469835.html), [record](https://trademark.justia.com/789/01/touchstone-78901250.html).
- Hallmark: marks listed for Hallmark Insurance Company, alongside the Hallmark Cards brand at hallmark.com — [Justia](https://trademark.justia.com/owners/hallmark-insurance-company-inc-154380), [hallmark.com](https://www.hallmark.com/).
- Proofmark: a US PROOFMARK record exists on Justia (goods and status not read) — [Justia](https://trademark.justia.com/764/63/proofmark-76463725.html).
- Assay: Justia lists many ASSAY-formative records, including a plain ASSAY record, ASSAY CENTRAL, ASSAY EXCHANGE and an owner named Assay, LLC (classes not read; most titles point to laboratory products) — [ASSAY record](https://trademark.justia.com/773/46/assay-77346860.html), [Assay, LLC](https://trademarks.justia.com/owners/assay-llc-1480919), [ASSAY EXCHANGE](https://trademark.justia.com/872/88/assay-87288904.html).
- Tally: Tally Solutions markets its accounting products under the Tally name — [tallysolutions.com](https://tallysolutions.com/global/about-tally/).
- Attest-family marks exist (ATTEST, ATTESTOR), which sit close to Attestry — [ATTEST](https://trademarks.justia.com/883/41/attest-88341385.html), [ATTESTOR](https://trademarks.justia.com/874/53/attestor-87453042.html).

### Inferences
- Financial-services marks make Touchstone, Hallmark, Tally and Vouch the riskiest names for a finance tool, whatever their domain status.
- For the remaining names the practical risk is marketplace confusion with live products rather than a known registered mark.

### Gaps
- No trademark register (USPTO, EUIPO, UKIPO, Bangladesh DPDT) was searched directly; classes, status and owners of the records above were not read.
- No trademark search at all was run for Sextant, Cairn, Plinth, Ballast, Scrip, Tare, Lodestone, Docket, Gauge, Fathom, Vouch, Winnow, Citera or Findesk.

## Negative meanings, awkward pronunciations or unfortunate associations (English, Arabic, Bengali)

### Takeaway
Few hard blockers surfaced, but several names carry friction: Sextant's first syllable, Winnow reading as "win now", Scrip reading as a typo of "script", Lode's nicotine-pouch namesake, and Gauge and Plinth being hard to spell or say. The Arabic and Bengali notes below are the researcher's own judgement and need a native-speaker check.

### Cited Findings
- Lode shares its name with a nicotine-pouch brand — [getlode.com](https://www.getlode.com/).
- Hallmark's dominant association is greeting cards and gifts — [hallmark.com](https://www.hallmark.com/).
- Tally is the name of a widely sold accounting package, so South Asian users may assume a link — [tallysolutions.com](https://tallysolutions.com/accounting-software/).
- Attestry sits in vocabulary already used for software supply-chain attestation — [SLSA attestation model](https://slsa.dev/attestation-model).

### Inferences
(Unsourced linguistic judgement; treat as prompts for a native check.)
- Assay: opens with "ass"; has two pronunciations; search results are dominated by laboratory assays. In Arabic it can sound near words for grief or for disobedient; mild.
- Sextant: opens with "sex", which is awkward in Arabic- and Bengali-speaking settings and can trip content filters.
- Winnow: reads as "win now", an unhelpful echo for a finance tool.
- Scrip: looks like a misspelling of "script"; also slang for a prescription; in South Asian markets "scrip" means a listed share, which helps.
- Tare: sounds like "tear"; in colloquial Arabic a near-homophone means revenge; in Hindi and Urdu a near-homophone means stars. Mild.
- Plinth: the final "-nth" cluster is hard for many non-native speakers.
- Gauge: one of the most commonly misspelled English words.
- Cairn: pronunciation is unclear to non-native speakers; a cairn can also mark a grave.
- Proofmark: the everyday meaning is the stamp on a tested gun barrel.
- Ballast: can read as dead weight.
- Hallmark: "Hallmark movie" is shorthand for sentimental.
- Citera: means "to quote" in Swedish and sounds like a word for star in Urdu and Bengali; no negative found.
- Fin Desk: "fin" means "end" in French and Spanish; otherwise only generic.
- Touchstone, Fathom, Vouch, Docket, Lodestone: no negative found.

### Gaps
- None of the Arabic or Bengali associations was confirmed with a dictionary or a native speaker.
- Slang and regional senses in other languages of the owner's audience were not checked.

## Ranking of all candidates into three tiers

### Takeaway
No original candidate reaches the top tier. Three are usable with a modifier or with a caveat (Assay, Lodestone, Sextant); the other seventeen candidates, and the Lode spelling, should be avoided. The rule used: an exact-name product in finance, AI or developer tooling, or a famous mark, means avoid.

### Cited Findings
Tier 1, clear enough to use: none of the original 20.

Tier 2, usable with a modifier or a different spelling:
- Assay: best meaning on the list, but three same-name 2026 launches and taken modifiers; needs a modifier other than Desk — [Product Hunt: assay-3](https://www.producthunt.com/products/assay-3), [assaydesk.app](https://assaydesk.app/).
- Lodestone: namesakes are a game-server tool and a tiny AI launch, both far from finance — [ungh.cc mirror](https://ungh.cc/repos/Lodestone-Team/lodestone), [Product Hunt: lodestone](https://www.producthunt.com/products/lodestone).
- Sextant: lightest clash of the originals (two small 2026 launches), held back by its first syllable — [Product Hunt: sextant](https://www.producthunt.com/products/sextant).

Tier 3, avoid:
- Touchstone: registered investment-services marks — [Justia](https://trademark.justia.com/owners/touchstone-advisors-inc-678560).
- Hallmark: famous consumer mark plus an insurer — [hallmark.com](https://www.hallmark.com/).
- Winnow: collides with a core Rust crate — [crates.io/crates/winnow](https://crates.io/crates/winnow).
- Fathom: an AI notetaker and a finance reporting product both own it — [fathom.ai](https://www.fathom.ai/), [fathomhq.com](https://www.fathomhq.com/).
- Vouch: a licensed insurer and a 5k-star trust project — [vouch.us blog](https://www.vouch.us/blog/vouch-raises-90-million-in-new-funding-and-launches-insurance-carrier).
- Docket: a funded AI company of the same name — [TechCrunch](https://techcrunch.com/2024/07/25/zoominfo-alum-raises-15m-for-startup-that-builds-ai-sales-engineers).
- Tally: accounting-software brand and an AI bank-transaction tool — [tallysolutions.com](https://tallysolutions.com/accounting-software/), [ungh.cc mirror](https://ungh.cc/repos/davidfowl/tally).
- Tare: a fintech already trades as Tare — [tare.ai](https://tare.ai/).
- Plinth: funder due-diligence software plus two AI projects share it, and it is hard to say — [plinth.org.uk](https://www.plinth.org.uk/features/ai-grant-management).
- Cairn: crowded with AI and developer tools — [ungh.cc mirror](https://ungh.cc/repos/oritera/Cairn), [cairn.dev](https://cairn.dev/).
- Gauge: a known test framework and a top npm package — [npmjs.com/package/gauge](https://www.npmjs.com/package/gauge).
- Attestry: the coinage is already an AI verification product — [attestry.ai](https://attestry.ai/).
- Citera: two live products, one about AI citations — [citera.app](https://www.citera.app/), [getcitera.com](https://www.getcitera.com/).
- Proofmark: a finance-verification app and several tools use it — [proofmark.app](https://proofmark.app/).
- Ballast: four 2026 launches, one in investing — [Product Hunt: ballast-3](https://www.producthunt.com/products/ballast-3).
- Scrip: ledger-based rewards infrastructure owns scrip.dev, and it reads as a typo — [scrip.dev](https://scrip.dev/).
- Fin Desk / Findesk: generic, and identical to an AI accounting platform — [findesk.ua](https://findesk.ua/).
- Lode: intelligence-analysis platform and a nicotine brand — [app.lode.ai](https://app.lode.ai/login?from=%2F), [getlode.com](https://www.getlode.com/).

### Inferences
- The owner's existing names (Slate, Mason, Brew, Cue) are also common words with famous namesakes, so the owner tolerates handle clashes; the stricter bar here comes from the finance setting, where same-name financial brands carry more risk.
- If one original must be kept, Assay with a non-Desk modifier is the strongest on meaning and Lodestone the safest on clash.

### Gaps
- Tier calls rest on a quick screen; a namesake judged "small" could be larger than its public footprint suggests.

## Additional names in the same taste, with the same checks

### Takeaway
About 70 further words were screened; nearly every familiar English craft word already carries a 2025 or 2026 AI-era product. Twelve proposals follow, nine of them clear enough to use, with the cleanest namespaces belonging to Bengali-rooted words and a few obscure English craft words.

### Cited Findings

Proposal table (observed 25 Dec 2026; same column rules as the master table; none had a same-name repository in the Sourcegraph index).

| Name | Meaning and fit | Clash observed | GitHub handle | crates.io / npm | Domains: com · dev · app · ai · sh · get-.com | Tier |
|---|---|---|---|---|---|---|
| Nikti | Bengali for the small precise balance used to weigh gold and silver | None found; no Product Hunt product | taken | free / free | 2018, listed for sale · none · 2026 · 2026 · no DNS · none | 1 |
| Prill | The button of metal left by an assay; also a small bead | A laboratory information app named Prill (registered Oct 2026), unrelated field | taken | free / free | 2001, Brazilian shop · 2023 · 2026 · not verified · no DNS · 2026 | 1 |
| Reeve | Manor official who handled the money and answered for the accounts | Reeve, a landlord repair service (2025); no Product Hunt product | user | taken (48 downloads) / taken (19 per week) | 1996, radio observatory · 2019 · 2023 · 2020 · reg · 2025 | 1 |
| Perpend | To ponder or weigh carefully; also a masonry term | Only parked pages; perpend.app says coming soon | taken | free / free | 1999 for sale · 2026 · 2026 · 2025 · no DNS · none | 1 |
| Benchstone | A sharpening stone kept on the workbench; bench plus touchstone | None found; benchstone.app was registered on 22 Dec 2026 by an unknown party | taken | free / free | 1999 · none · 2026 · none · no DNS · none | 1 |
| Nirikh | Bengali for the going market rate, and the standard by which something is judged | None found | free | free / free | 2018 · none · none · none · no DNS · none | 1 |
| Trutine | From the Latin for a pair of scales; archaic "to weigh" | None found | taken | free / free | reg (March 2026) · none · none · none · no DNS · none | 1 |
| Nojor | Bengali for watch or attention, from the Arabic for look and consideration | None found | taken | free / free | 2025, blank page · none · none · none · no DNS · none | 1, with a meaning caution |
| Etalon | A standard of measurement in French and Russian usage | No software namesake found; a posture-bra brand uses it | user | free / free | 2003 for sale · 2024 · 2020 · 2018 · reg · none | 1, weaker on taste |
| Cupel | The small cup used to assay gold and silver | Cupel, an AI training-data company; a `cupel` crate for LLM context management | taken | taken (396 downloads) / free | 2000 reseller · 2026 · 2026 · 2025 · reg · 2026 | 2 |
| Kerf | The slit a saw removes, the allowance a woodworker accounts for | Kerf, an MIT-licensed local CAD environment with an LLM chat | taken | taken (731 downloads) / free | 1998 · 2020 · 2025 · 2025 · reg · 2025 | 2 |
| Stet | Proofreader's mark meaning let it stand | STET, a payment-infrastructure operator based in France; an active `stet` Rust crate (239,434 downloads) | user | taken / free | 1995 · 2024 · 2026 · 2018 · reg · 2024 | 3 |

Evidence:
- Nikti: the Bangla dictionary entry describes a small balance for fine measurement, used to weigh gold and silver exactly — [eBanglaLibrary: নিক্তি](https://www.ebanglalibrary.com/160057/%e0%a6%a8%e0%a6%bf%e0%a6%95%e0%a7%8d%e0%a6%a4%e0%a6%bf/); Product Hunt has no product of that name (closest is Nikto) — [Product Hunt search](https://www.producthunt.com/products/nikto); nikti.com forwards to a brand-name marketplace — [brandsly.com](https://brandsly.com/name/nikti.com); nikti.app forwards to an unrelated site — [getmost.pro](https://getmost.pro/).
- Nirikh: the Bangla dictionary gives two senses, market price and rate or standard of judgement, with a Persian origin — [eBanglaLibrary: নিরিখ](https://www.ebanglalibrary.com/160503/%e0%a6%a8%e0%a6%bf%e0%a6%b0%e0%a6%bf%e0%a6%96/); the GitHub handle returned not-found — [ungh.cc/users/nirikh](https://ungh.cc/users/nirikh); only nirikh.com is registered (2018) — [rdap.org](https://rdap.org/domain/nirikh.com).
- Prill: an English dictionary lists the senses pellet or small bead, a nugget of virgin metal, and the button of metal produced in an assay; it also lists dialect verb senses of growing sour or tipsy — [kaikki.org: prill](https://kaikki.org/dictionary/English/meaning/p/pr/prill.html); getprill.com (registered 26 Oct 2026) serves an app titled Prill whose interface text concerns laboratory samples, blanks and reference materials — [app.getprill.com](https://app.getprill.com/); prill.com is a Brazilian shop — [prill.com](https://www.prill.com/); no Product Hunt product is named Prill — [closest match](https://www.producthunt.com/products/a-prill-a-day).
- Reeve: the medieval manorial reeve supervised labour on the lord's land and handled the manor's money, which made the role answerable for its accounts — [Wikipedia: Reeve (England)](https://en.wikipedia.org/wiki/Reeve_(England)); getreeve.com arranges repairs for self-managing landlords — [getreeve.com](https://getreeve.com/); reeve.com is Reeve Radio Observatories — [reeve.com](https://reeve.com/); the crate is a small script runtime — [crates.io/crates/reeve](https://crates.io/crates/reeve).
- Perpend: the dictionary sense is to ponder or consider — [dictionaryapi.dev: perpend](https://api.dictionaryapi.dev/api/v2/entries/en/perpend); perpend.app shows a parked coming-soon page (registered 10 April 2026) — [perpend.app](https://perpend.app/); perpend.com is on a name marketplace — [wyd.com](https://www.wyd.com/name/Perpend.com).
- Benchstone: benchstone.app was created on 22 Dec 2026 and serves a blank page; benchstone.com dates from 1999 — [rdap.org](https://rdap.org/domain/benchstone.app), [rdap.org](https://rdap.org/domain/benchstone.com).
- Trutine: trutine.com was created on 25 March 2026 and shows an access-restricted page; the other five patterns are unregistered — [rdap.org](https://rdap.org/domain/trutine.com).
- Nojor: only nojor.com is registered (2025) and it serves a blank page — [nojor.com](https://nojor.com/).
- Etalon: Product Hunt has no software named Etalon; a posture-bra brand launched under the name in 2023 — [Product Hunt](https://www.producthunt.com/products/etalon-posture-bra); etalon.com is for sale — [etalon.com](https://etalon.com/); the English dictionary sense is an optical filter device — [dictionaryapi.dev: etalon](https://api.dictionaryapi.dev/api/v2/entries/en/etalon).
- Cupel: the dictionary sense is a small receptacle used in assaying gold or silver — [dictionaryapi.dev: cupel](https://api.dictionaryapi.dev/api/v2/entries/en/cupel); getcupel.com is a company supplying vetted experts for AI training data — [getcupel.com](https://getcupel.com/); the crate manages LLM context windows — [crates.io/crates/cupel](https://crates.io/crates/cupel).
- Kerf: the dictionary sense is the groove or slit made by cutting or sawing — [dictionaryapi.dev: kerf](https://api.dictionaryapi.dev/api/v2/entries/en/kerf); a review describes Kerf as a free MIT-licensed CAD environment that runs locally with no account and an LLM chat — [androidexperto.com](https://androidexperto.com/apps/kerf/).
- Stet: the dictionary sense is the proofreader's instruction to let crossed-out text stand — [dictionaryapi.dev: stet](https://api.dictionaryapi.dev/api/v2/entries/en/stet); STET is a European payment-infrastructure operator based in France — [stet.eu](https://www.stet.eu/en/solutions/), [The Paypers](https://thepaypers.com/online-payments/stet-to-build-instant-payment-platform-for-european-psps--761704); the crate is an actively updated PostScript interpreter — [crates.io/crates/stet](https://crates.io/crates/stet).

Also screened and rejected (each has a live same-name product; observed):
- Adduce: three evidence tools already use it, including a local library that indexes papers and PDFs for agents and a Mac case-evidence notebook — [adduce.dev](https://adduce.dev/), [getadduce.com](https://getadduce.com/), [adduce.app](https://www.adduce.app/sign-in?redirect_url=%2F).
- Avouch: an npm package describes an ontology spec in which every claim cites its source — [npmjs.com/package/avouch](https://www.npmjs.com/package/avouch).
- Scruple: four live products (code checks, AI critics, pharmacy claims recovery, integrity standards) — [scruple.dev](https://scruple.dev/), [scruple.app](https://scruple.app/), [getscruple.com](https://getscruple.com/).
- Assize: an AI agent builder — [assize.ai](https://www.assize.ai/). Bursar: AI spend intelligence for finance teams — [getbursar.com](https://getbursar.com/). Taffrail: a rules engine for regulated financial advice — [taffrail.com](https://www.taffrail.com/). Tarebook: monthly fleet fuel-statement packs — [tarebook.com](https://tarebook.com/).
- Shelfmark: a 4,361-star repository — [ungh.cc mirror](https://ungh.cc/repos/calibrain/shelfmark). Mohor: a Bangladeshi game top-up platform and an eSignature API — [getmohor.com](https://getmohor.com/), [mohor.dev](https://mohor.dev/). Kula: an AI recruiting system — [kula.ai](https://www.kula.ai/). Hone: an AI agent company — [hone.com](https://hone.com/). Quern: meeting transcription and a device server for AI coding — [quern.app](https://quern.app/), [quern.dev](https://quern.dev/).
- Fettle: a portfolio and ERP product — [fettle.app](https://www.fettle.app/). Lodemark: an AWS DevOps firm and an AI governance layer — [lodemark.ai](https://www.lodemark.ai/), [lodemark.dev](https://www.lodemark.dev/). Vetro: fiber-network software — [vetro.com](https://vetro.com/). Deckle: an events app and an email stack — [deckle.app](https://deckle.app/), [getdeckle.com](https://getdeckle.com/).
- Taken on registries or by popular repositories: Loupe (npm, 71.6M downloads a week) — [npmjs.com/package/loupe](https://www.npmjs.com/package/loupe); Poise (crate, 820,692 downloads) — [crates.io/crates/poise](https://crates.io/crates/poise); Agate (crate and a 1,200-star library) — [crates.io/crates/agate](https://crates.io/crates/agate); Signet, Whetstone, Mintmark, Countermark, Proofhouse, Vernier, Binnacle, Steelyard, Counterfoil, Trammel, Pyx, Gage (developer or agent tools on npm or crates.io, most dated 2026) — [npmjs.com/package/proofhouse](https://www.npmjs.com/package/proofhouse), [crates.io/crates/trammel](https://crates.io/crates/trammel).
- Clear but weaker reserves: Basanite (the touchstone rock; only the .com is registered), Nikhad (Bengali for unalloyed; only the .com is registered), Khati (Bengali for genuine; only the .com, parked) — [rdap.org](https://rdap.org/domain/basanite.com), [nikhad.com](https://nikhad.com/), [khati.com](https://khati.com/).

### Inferences
- The owner already uses Bengali words (Rosid, Botam, Prohor), so Nikti and Nirikh fit the existing family while giving the cleanest namespace.
- Prill and Reeve are the closest match to the one-syllable English names the owner likes (Burl, Cue, Tack) that still have room.
- Unsourced language notes: Kerf may echo a colloquial Arabic word for disgust, which is a second reason to hold it at tier 2; Nojor's root also appears in the Bengali phrase for the evil eye and in the word for surveillance; Nirikh ends in a "kh" that English speakers will flatten to "k"; Trutine has no settled pronunciation; Perpend opens with "perp"; Etalon means stallion in French; Prill is also the trade word for fertiliser pellets.
- Any "Assay" modifier should be checked the same day it is chosen, because Assay Desk, Assayer and Assaybench were all claimed during 2026.

### Gaps
- Trutine's meaning, the masonry sense of Perpend, the workshop sense of Benchstone and the "measurement standard" sense of Etalon were not confirmed with a fetched source.
- The Arabic and Bengali associations for the proposals were not checked with a native speaker.
- The identity of whoever registered benchstone.app three days before this check is unknown.
- No trademark search was run on any proposal.

## Top-5 shortlist, with repository name and tagline

### Takeaway
The shortlist is Nikti, Prill, Reeve, Perpend and Benchstone, in that order, with Nirikh as the reserve and Assay (with a non-Desk modifier) as the only original worth keeping.

### Cited Findings
1. Nikti. Fit: the goldsmith's fine balance is a real instrument for weighing precious metal exactly, which mirrors weighing a financial claim against its source; two syllables, craft object, sits beside Rosid and Prohor. Clearance: free on crates.io and npm, no product found, three alternate domains unregistered — [eBanglaLibrary: নিক্তি](https://www.ebanglalibrary.com/160057/%e0%a6%a8%e0%a6%bf%e0%a6%95%e0%a7%8d%e0%a6%a4%e0%a6%bf/), [rdap.org](https://rdap.org/domain/nikti.dev). Repository: `nikti`. Tagline: A fine balance for financial claims.
2. Prill. Fit: the bead of true metal an assay leaves behind, so the name says "what survives the test"; one syllable, material word, sounds like Burl. Clearance: free on both registries, one unrelated lab-software namesake — [kaikki.org: prill](https://kaikki.org/dictionary/English/meaning/p/pr/prill.html), [app.getprill.com](https://app.getprill.com/). Repository: `prill`. Tagline: Keep what survives the assay.
3. Reeve. Fit: the officer who watched the estate and answered for its accounts, matching portfolio watchkeeping and audit-ready reports; one syllable, a trade name like Mason. Clearance: only a landlord-repair service and two tiny packages share it — [Wikipedia: Reeve (England)](https://en.wikipedia.org/wiki/Reeve_(England)), [getreeve.com](https://getreeve.com/). Repository: `reeve` (package name `reeve-desk`, since the crate and npm names are taken). Tagline: Keeps watch on the portfolio and answers for every figure.
4. Perpend. Fit: an old verb for weighing something carefully before judging, with a second life as a stonemason's term, so it pairs with Mason and Slate. Clearance: free on both registries; only parked pages hold the domains — [dictionaryapi.dev: perpend](https://api.dictionaryapi.dev/api/v2/entries/en/perpend), [perpend.app](https://perpend.app/). Repository: `perpend`. Tagline: Weigh every claim before it goes in the report.
5. Benchstone. Fit: says "workbench" and "touchstone" in one plain compound, in the pattern of Plumbline; easy to say. Clearance: free on both registries, no product found, but benchstone.app was registered on 22 Dec 2026 — [rdap.org](https://rdap.org/domain/benchstone.app). Repository: `benchstone`. Tagline: The local evidence workbench: test the claim, cite the source.

Reserve: Nirikh, the cleanest namespace found (GitHub handle, both registries and five of six domains free) — [ungh.cc/users/nirikh](https://ungh.cc/users/nirikh), [eBanglaLibrary: নিরিখ](https://www.ebanglalibrary.com/160503/%e0%a6%a8%e0%a6%bf%e0%a6%b0%e0%a6%bf%e0%a6%96/). Repository: `nirikh`. Tagline: Judge every claim by the evidence.

### Inferences
- Nikti leads because it is the only name that is short, a real craft instrument, tied directly to weighing gold, and clear on every check.
- If the owner wants an English word first, Prill is the pick; if a familiar word matters more than a clean namespace, Assay with a modifier other than Desk is the fallback.
- Whichever name is chosen, the repository should sit under the owner's own account, and the landing page on GitHub Pages, since exact handles and .com domains are gone for all of them.

### Gaps
- Sound is a matter of taste: the owner rejected Nacre on sound alone, and none of these has been said aloud to the owner.
- A same-day recheck is needed before committing, because several of these words gained registrations within the last weeks of 2026.
- Formal trademark clearance in the owner's markets has not been done for any shortlisted name.
