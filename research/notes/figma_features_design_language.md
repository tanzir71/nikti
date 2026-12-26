# Figma file "Lameh Light Mode": product features, flows and visual design language

Read for these notes: frame structure and text-layer names of all 37 pages, 26 frame screenshots, and variable definitions of 3 frames (67 read-only Figma calls; nothing was created or edited). Auto-named text layers stop at about 40 characters, so long copy is confirmed only where a screenshot exists. Mock company and person names are left out. Idea tags: **[L]** local-friendly, **[A]** needs adapting, **[S]** server-only.

## 1. What does each page show: feature, screens, user actions, inputs, outputs and distinctive ideas?

### Takeaway
The file draws one analyst research product as about 20 shipped-screen pages plus about 15 dated concept pages. The newest pages (15 to 20 Dec) converge on two ideas: every document shows one figure and one sentence tied to a page, and repeatable work is a workflow written as sentences that ends in a list of sourced answers.

### Cited Findings

#### Table of pages

| Page (node id) | What it shows | Depth |
|---|---|---|
| Cover (1688:2372) | Title card with the newest General documents screen | short |
| General documents · explore by insight · 20 Dec (1677:6394) | Insight-first library of public documents | deep |
| Data room & workflows · simplified · 17 Dec (1597:9298) | File intake and sentence-built workflows, three steps each | deep |
| Workflows · Palantir research · 15 Dec (1441:27027) | Workflow builder, use cases, competitor research | deep |
| Stakeholder requests · v2 · 7 Dec (1291:6235) | Guided document requests to outside contacts | short |
| Stakeholder requests · concept v1 · 7 Dec (1262:479) | Access marks, chasing, review | short |
| Intelligence · response flow · 6 Dec (1240:5813) | One chat turn from send to answer | deep |
| Excel add-in · task pane · 1 Dec (1170:1702) | Chat pane states inside a spreadsheet | short |
| Sharing · 30 Nov (1128:6325) | Share sheet, roles, library, approvals | deep |
| Uploads · 30 Nov (1080:12359) | Upload from any screen, freshness, receipts | deep |
| Boards · 29 Nov (978:10745) | Tile dashboards built by asking | deep |
| Agentic workflows · 25 Nov (898:4663) | Runs, tools, playbooks, background processes | deep |
| Specula · Deck templates · 23 Nov (841:420) | Slide templates and fit rules | short |
| Intelligence (44:7547) | Shipped chat with workspace tree and history | short |
| Modal (18:3073) | Import-statements modal | short |
| View Analysis (18:3072) | Company statement tables | deep |
| Sector Analysis (19:5739) | Peer tables and graph builder | deep |
| Research (21:6832) | Notebook: outline, document, chat | deep |
| Dashboard (0:1) | Company card grid | deep |
| Legora Reference (1:1999) | Marketing visuals, glass calibration | short |
| Overlays & Radius (101:498) | Radius scale and every overlay type | deep |
| Specula (101:499) | Question-tree research runs | deep |
| Fund Intelligence (101:500) | Fund overview and holdings matrix | deep |
| Ask Fahed (101:501) | Analyst threads, data apps, scheduled playbooks | short |
| Operating Insights (135:1283) | Generated operating report and its states | deep |
| Intelligence — Task-led UX (146:1289) | Chat with workspace files, progress, preview | deep |
| Ontology (223:10603) | Knowledge graph | deep |
| Intelligence — Tool calls (205:498) | Work feed: plan, tool groups, steps | deep |
| Company data tabs (178:574) | Accounting errors, statement diff, other-document tables | deep |
| Accounting Errors — refined (215:498) | Failing-check table with staged edits | deep |
| Forensics — restatement review (351:498) | What later filings changed, and why | deep |
| Document viewer — loading (378:498) | One loading pattern for all file types | deep |
| Forensics — superseded · warm palette (398:2107) | Earlier copy of the forensics page | short |
| Charts — design system (482:420) | Palette, mark specs, patterns | deep |
| Mobile web · 10 Nov (593:420) | Phone rules, components, screens | short |
| Data room & General documents · 17 Nov (738:420) | Findability, preview, download | short |
| Data room & requests · v3 · 8 Dec (1376:27027) | Company lists, monitoring, requests | short |

#### Priority pages

**General documents · explore by insight.** Frames: 00 In one glance; 01 Start; 01 B Start, more visual (headed "final"); 02 Go down the hierarchy; 03 Open; 04 Ask; 05 When there is less to say; 06 Backend; Parts · document pages; Earlier versions. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1677-6394)
- The user filters by section and sector, reads rows of eight file cards, drills Everything → Sector → Publisher → File, or switches to a plain Files view. Inputs: section, sector, language, order (biggest change, newest, most opened), search or question. Outputs: a lead figure and sentence per file, three to five insights in page order, a one-line summary per row. [01 B screen](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1713-4739)
- File card = figure + sentence + tinted title strip; wide cards add a mini chart, trend or meter; a stack means several editions; a hover card after half a second lists insights with page numbers and an open-at-page button, with nothing generated on hover **[L]** [Hover · two kinds](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1714-5383).
- Reader: insight list on the left, PDF on the right opened at the cited page with the passage marked, thumbnails only for cited pages, "open next" suggestions **[L]** [03 Open screen](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1684-1100).
- A figure must appear on the page it cites or the insight is dropped; an older edition is flagged when a newer figure exists; summaries follow the reading language; a wrong insight can be reported **[L, report A]** [05 cases](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1687-2425) [06 Backend](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1715-5380).
- Ask: the search field takes a question and answers with a set of files, says when the figure is not in the library, and offers a notify-me **[L, notify A]** [04 Ask](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1678-20).

**Data room & workflows · simplified.** Frames: 00 In one glance; 01 Data room; 02 From the financial statements; 03 File workflows; 04 Workflows (build, run, share); 04 input and review; 04 past runs; 04 any outcome; 05 After sharing; 06 Edge cases; 07 and 08 Engineering; Parts. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1597-9298)
- Data room: drop files anywhere; sorting runs in the background; a question appears only when the app is unsure (which company), and a check pill confirms or corrects a guessed kind or period **[L]**. Each row shows its origin (upload, workflow, chat, request, email) and latest version; a strip lists what is new since the last visit **[L]**. Who-can-see column and sender tabs **[S/A]**. [Output screen](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1597-10195)
- Drop a file on a statements table and the missing quarter fills in, followed by a receipt (figures added, confirm period, undo) kept 30 days **[L]** [02](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1607-1343). Duplicates open the existing copy, newer versions stack, language copies share one row **[L]** [06 Edge cases](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1597-9319).
- Workflows: stages Describe, Check, Share, Review. The typed job becomes sentence steps with underlined editable values, "Assumed" markers and a list of assumptions to change **[L]**. Triggers: by hand, on a date, when something arrives, when a figure changes; step kinds Step, If, For each, Wait **[L]**. A side panel holds the question list and who to ask **[L, people A]**. Output: PDF, Excel, deck, Word or answers only **[L]**. [Check screen](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1606-1314) [Choose what it makes](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1664-6207)
- Run result separates answers found in files from "no page found" with the closest pages; missing ones become a ready-to-copy message and a link the contact answers on a phone page **[L result, S link]**; replies join the finished run and accepting creates a new version **[A]** [Share screen](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1597-11111) [Reply lands](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1653-5974).
- Review: output with a source reference per answer, a who-did-what timeline, version menu, see changes, and an every-run or just-this-one choice; past runs; edits apply from the next run; rehearsal on a past quarter **[L]**; public link list **[S]** [Final output](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1597-11288) [Past runs](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1649-4983) [After sharing](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1640-3988).

**Workflows · Palantir research and one experience.** 40 frames in five groups: The builder (00 to 06), Full circle (07 to 12), Use cases on screen (13 to 18), Use cases and plan (19 to 23), Research (24 to 33). [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1441-27027)
- Chat and canvas edit the same steps; steps the user placed are marked as theirs and never overwritten; additions can be kept or undone together; the assistant may voice a doubt without changing a step **[L]** [01 The builder](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1476-6191) [00 In one page](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1485-6305).
- Eight verbs carry fixed permissions: Read, Compare, Calculate, Draft run alone; Test stops when unsure; Update waits and shows old beside new; Ask is approved once a round; Tell depends on the audience; trades, payments and final valuations are never a step **[L, Ask/Tell A]** [12 What merges](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1453-5379).
- Formulas worked on a real company while writing, branches, a rehearsal on a past record, and the old version running until the new one is accepted **[L]** [04 Power](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1472-5818). Roles sheet with four roles **[S]** [05 Share](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1474-6002).
- Any screen starts a workflow pre-filled with what is on it; a saved filter doubles as a trigger; a running page shows live counts per step **[L]** [09](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1453-5699) [10](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1453-5720) [31 What to borrow](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1449-5698).
- Use-case screens share one layout: mismatches left, the proving page right, one person deciding. Examples: deal deck to committee memo, rent roll against leases, questionnaire filled from own files and left blank where no page supports an answer **[L]** [13](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1512-7745) [16](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1504-7020).
- Sixteen recurring jobs ranked; six first: results note, disclosure watch, quarterly accounts, covenant test, Shariah rescreen, fund limit watch **[L]** [21](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1450-5321).

**Intelligence · response flow.** Sections: 00 Read me; 01 Components; 02 One turn with tools (T1 to T6); 03 Answers that need no tools; 04 Before every tool group (R1 to R4); 05 Images and files; 06 Motion tokens; 07 Code plan. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1240-5813)
- Rules, all **[L]**: one live status line per turn; a quiet dot grid for the first 400 ms and a label only after; a shown label stays at least 600 ms; text never snaps and finishes revealing within 600 ms [Read me](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1246-737).
- A lead sentence (what and why, two lines at most, no tool names) opens each tool group; a finished group folds to one line naming what it found; the work card shows three one-line rows plus "show earlier steps"; on the first answer word the groups merge under "How this was answered · steps · sources" [04](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1244-514) [Components](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1240-5815).
- Attachments show as themselves: 56 px tray tiles, 120 px squares for two to four images, one image up to 280 wide, file cards 248 × 56 with first-page preview, type, size and upload progress [05](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1245-699). Motion table: fold 220 ms, status-in 160 ms, shimmer 2.2 s, bubble-in 180 ms, reduced-motion variant [06](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1246-570).

**Intelligence — Tool calls.** Frames: 01 Running, first tool group open; 02 earlier group folded, next open; 03 finished group opened, one step opened; 04 a step failed; 05 Done, work folded under the answer; 05b work opened; 06 Long group, parallel specialists; 07 to 09 dark; component section. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=205-498)
- Ideas **[L]**: plan card with done, running, pending and failed items; narration sentences between groups; step rows with action plus object and a one-line result; "Thought" rows; specialist rows with step counts; a step opens an inset detail panel; a live line counts steps, sources and specialists [02](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=208-640).

**Intelligence — Task-led UX.** Frames: 01 Ready; 02a Running, progress closed; 02b progress open; 02c "This prompt" filter; 02d workspace collapsed; 03 Document inspection while running; 04 Completed with a new output; 04b activity expanded; 05 Partial run; 06 Dark; 07 Compact 1280; components. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=146-1289)
- Ideas **[L]**: workspace tree with counts and per-file usage marks (being read, cited, attached); an All files or This prompt switch; a header progress chip opening a popover; activity lines (started, cited file and page, completed); composer accepts redirects mid-run; preview docks right and labels the file as being read; an output card when a file is made; a partial run says what was verified and why it stopped [03](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=160-2410) [04](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=160-2940) [05](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=161-3725).

**Sharing.** Sections 00 Brief to 09 What to build first, components, video source. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1128-6325)
- One Share control in the same place on chat, company page, deck, board and document, with three moves: share, send, keep **[A]** [01](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1128-6332). Verbs can view, can continue (own copy with full context), can edit, owner; link reach limited to people, department or organisation **[S]** [02](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1128-6338). Live or snapshot **[A]**. Send by email, WhatsApp or Teams as a secure link **[S]** [03](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1128-6344). Approval grid of destination by sensitivity label **[S]** [04](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1128-6350). Library of kept answers, decks, boards and playbooks with a verified-until mark and reuse count **[A]** [05](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1128-6356). Recipients see closed sources named but locked **[S]** [06](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1128-6362); admin and audit log **[S]** [07](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1128-6368).

**Uploads.** Sections 00 to 10 plus video source. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1080-12359)
- Seven ways in: pinned add-documents, ⌘U or paste, drop anywhere, chat paperclip, gap prompt **[L]**, email-in **[S]**, phone share sheet **[A]**; all land in Ongoing processes [01](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1082-152).
- Freshness per company (current, expected, due, late, updating) from period end plus usual reporting lag; a gap prompt sits where the missing period belongs **[L]** [03](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1086-429). In chat the file answers first and keeping it is offered second **[L]** [04](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1087-365).
- Pipeline: fingerprint for duplicates, quick read, identify company, type and period with confidence, version and language pairing, merge by source rank **[L]** [07](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1102-2402). Receipt of values added, updated and held for review **[L]**; inferred ownership and credit (supplied, extracted, verified by) **[A]** [10](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1108-3422).

**Boards.** Sections 00 Brief; 01 The board; 02 Four lenses; 03 Ask; 04 Trust; 05 Read; 06 Starting from nothing; 07 Built on today's backend; 08 Fast by design; 09 Drop a file anywhere; 10 What to build next; components; video. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=978-10745)
- A context bar (peers, period, currency, scenario) links every tile; tiles: KPI with sparkline, line chart with events pinned from filings, peers monitor, theme-by-company heat table, filings feed, regression tile, analyst note with live values, watch rules **[L, live prices A]** [B-1 board](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=987-105).
- Four lenses (Board, Sheet, Console, Read); one bar for questions or typed functions; a request returns a plan with coverage stated before a tile is built; any value opens its formula and source values **[L]** [02](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=989-633) [03](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=991-792) [04](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=993-1136).
- Comfortable or Compact density; read as doc, deck or brief; boards start from a description, company, session, documents or template; four timing bands; dropped spreadsheets become table tiles **[L]** [05](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=994-1235) [06](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1005-1378) [08](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1035-3402) [09](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1064-8417).

**Agentic workflows.** Sections 00 Brief; 01 Model; 02 Runs never block; 02 v2 Ongoing processes; 03 Tools; 04 Explainers; 05 Playbooks v1 to v3; 06 Outputs; 07 Other agents; 08 Touchpoints; 09 Use cases; 10 Build next; 11 Split view. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=898-4663)
- Every job is a run: plan, steps, check, outputs **[L]**; started from a composer, page action or trigger **[L]**, or email, chat channel or another agent **[S]** [01](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=904-10).
- One contract per tool with a person view and a machine view, declaring side effect and whether it asks first **[L]** [03](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=912-1291). Explainers: any figure opens "read from, converted, cross-checked, used in"; numbered guide pins; a claims list marked supported or conflict **[L]** [04](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=913-1325).
- Playbook = a saved prompt, run from a calm panel (search, pick, run) on any screen **[L]** [05 v3](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=940-4740). Ongoing processes in three sizes (rail icon, dock, side sheet) with filters needs you, running, failed, done **[L]** [02 v2](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=969-7310). Tools offered to other assistants with per-connection limits and log **[A]** [07](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=919-2685).

**Ontology.** Early full-screen graph frames, entity node components in four sizes, a Knowledge Graph section (Graph, Person selected, Sectors), a parked Map section, Relationship clarity v1 to v4. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=223-10603)
- Ideas **[L]**: lanes around one entity (owned by, where its directors also sit, owns) instead of a free graph; Simple or Network toggle with hop count; typed edge labels carrying weight; collapsed "+N people" stubs; filters for board, management, ownership and former roles; navigator minimap, legend, zoom [v2 Relationship lanes](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=788-25328).

**Forensics — restatement review.** Frames: FX-1 Review overview; FX-2 Finding opened; FX-3 Totals cell opened; FV-1 Visual overview; FC-1 Overview, sections collapsed; FC-2 Findings as data, copying; FC-3 Cause chains as data, copied; dark twins; an organisation board. [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=351-498)
- Ideas **[L]**: lettered schedules A to G, each answering one question; a one-sentence conclusion with five counts; a materiality setting; priority changes traced as cause chains whose steps are labelled by evidence kind (filed figure, company note, the app's reading, not in what we have); stable finding refs; Chart or Data toggle; a totals grid with a bridge popover; copy as tab-separated, CSV, Markdown or JSON; export working paper [FC-1](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=428-498) [FC-2](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=431-498) [FX-3](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=361-1005) [Board](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=364-1757).

**Accounting Errors — refined** and **Company data tabs.** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=215-498) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=178-574)
- AE frames R1 to R6: sections closed, open with mismatch tooltip, failing row opened, value edited with Pending Edits, dark. Failing rows expand to formula lines, calculated, extracted and difference; edits are staged in a floating panel and applied together **[L]** [AE-R3](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=217-1943) [What stays, what changes](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=219-2277).
- Data tabs: FS Diff keeps a rail of saves (each upload or re-merge) and a change grid with a review-first list; Other documents data merges tables from yearly reports with contents, search and a source popover per figure; each tab has a board of empty, running, failed and read-only states **[L]** [FD-1](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=187-1383) [OD-1](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=190-2335) [States](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=191-3019).

**Document viewer — loading.** Frames DV-1 to DV-5. Nothing new for 200 ms, then a skeleton shaped like the result, a 3 px progress rail, one centred status pill and a state word in the header; real progress once size is known; a slow card after 8 s; an error with reason and retry **[L]** [DV-4 rules](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=383-1179) [DV-1](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=381-704).

**Charts — design system.** Sections: foundations, patterns light and dark, before and after, premium palette options, Preferences · chart colours. Eight categorical slots in fixed order, an emphasis mode, a sequential ramp, polarity colours for bridges only, a "how many colours" table, an always-on hairline grid, and a table toggle and export on every chart; palettes selectable per user, including import from an image **[L]** [Foundations](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=482-421) [Preferences](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=712-3662).

**Dashboard.** Light, dark and component frames. Company cards three across: monogram, bilingual name, sector and listing tags, market cap, earnings date, analysed years, folder, add docs, view analysis; toolbar with a two-way switch, wide search, sort and filter **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=5-644).

**Research.** Notebook, light and dark: document outline tree with browse and upload, tabbed document viewer with a floating zoom and page bar, assistant pane with a generated table, source bullets and add-to-chat or add-to-document **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=37-1251).

**View Analysis.** Statement table (fixed or as reported, growth or seasonal, units, currency, split screen, year chips, growth under each value) and a summary page listing analysis sections **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=30-1985) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=32-2008).

**Sector Analysis.** Custom table of companies by ratios, a gallery of saved graphs, and a graph view with line, bar or stacked, time-range slider, company and metric chips **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=35-1828) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=48-1912).

**Fund Intelligence.** Overview (KPI strip, largest holdings bars, allocation by sector, asset class or geography, holding trend, performance and risk tables) and a funds-by-holdings matrix **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=107-498) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=107-1096).

**Operating Insights.** Report, No merged reports, Running, States. Report has on-this-page navigation, a headline finding, source chips (year and page), KPI tiles, outlook rows tagged plan, target, guidance or risk, tables with a "what this shows" footer; the running state counts verified findings; a states board covers ready, stale, failed, request error and re-running with the previous report kept **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=136-498) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=138-1027).

**Specula.** Home, Run, ideation (report, coverage dossier, memory review, deck studio, aesthetic system, context model), unified concept, deck-first, map view. One question becomes a tree of sub-questions marked answered, working or suggested, with a final-answer pane and save-as-playbook; numbers in prose are chips (reported, projected, unverified); context layers show token cost and a post-run memory review **[L, firm and client layers A]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=104-859) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=337-498) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=338-498).

**Overlays & Radius.** Radius scale, expanded navigation, account menu, dropdown, tooltip, notifications and ongoing-processes popovers, filter popover, import modal **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=103-648).

#### Remaining pages (metadata only)
- **Cover**: file title, a "product design" label and a clipped copy of the General documents screen [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1688-2372).
- **Stakeholder requests v2**: data room overview by document kind, a three-step new request with live preview, a branded request page, seven kinds of request, and review that reads the file beside its checks **[S; A as a local question list]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1291-6235).
- **Stakeholder requests v1**: access marks, a coverage grid of document types by period, a seven-touch reminder plan, a code-instead-of-account response page, tracker, review **[S; coverage grid L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1262-479).
- **Excel add-in**: pane states at 320 to 720 px (loading, empty with starters, selection chip, running, plan card before changes, changes to review with tinted cells and undo), responsive rules, transitions **[A]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1170-1702).
- **Specula deck templates**: three templates of seven slide types, per-field content budgets, five palettes, a rule adding a visual to sparse slides, image replacement **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=841-420).
- **Intelligence**: workspace tree, history panel with company and pattern filters, answer with resources and a sources chip, composer with status row, ask-before-changes and output options **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=44-7547).
- **Modal**: import statements by market, report type and years with a selectable company list and import status per company **[A]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=18-3073).
- **Legora Reference**: glass-blur calibration frames and marketing panels **[reference only]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1-1999).
- **Ask Fahed**: analyst threads, data apps built by describing them, weekly scheduled playbooks **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=101-501).
- **Forensics superseded**: the same forensics frames in an earlier palette [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=398-2107).
- **Mobile web**: breakpoints, five-tab bar, bottom sheets, type scale, component library, about 20 screens in two themes **[not needed for desktop]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=593-420).
- **Data room & General documents · 17 Nov**: typed words becoming filters, preview docked beside the list with keyboard stepping, year-by-period grid, file naming rules **[L]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=738-420).
- **Data room & requests v3**: company list filters, keep-updated documents with see-changes and undo, monitoring list, requests list, analyst role view, right-to-left page **[L for monitoring; S for requests and roles]** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1376-27027).

### Inferences
- Later pages supersede earlier ones: playbooks, file workflows and requests merge into one "workflow"; the 20 Dec General documents page replaces the 17 Nov folder view as the default.
- The strongest transferable pattern is "claim → page": insights, answers, tiles and findings all link to a page or cell.

### Gaps
- Stakeholder, Excel, deck-template, mobile, Legora, Ask Fahed and both older data-room pages were read from metadata only.
- Annotation notes on Task-led UX and Tool calls are component instances whose text is not in metadata.

## 2. Which ideas need an organisation or server, and which work for one person on one machine?

### Takeaway
Most reading, checking and explaining ideas are local-friendly. What needs a server is anything with a second person: links, roles, approvals, reminders and outside reply pages.

### Cited Findings

| Idea | Tag | Local-only adaptation |
|---|---|---|
| Insight cards, hover cards, open at cited page, page check [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1677-6394) | L | Generate once per file on import, store beside the file |
| Row order by most opened, weekly summaries [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1715-5380) | A | Count the user's own opens; run summaries on app start or on demand |
| Notify when a figure arrives, report a wrong insight [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1678-20) | A | Local watch list; "hide and note why" kept in a local log |
| Data room intake, provenance column, receipts, versions [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1597-9298) | L | Watched folders plus a local index |
| Who can see it, sender tabs [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1597-10195) | S | Drop; keep only a "source" facet |
| Workflow builder, triggers, rehearsal, versions [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1441-27027) | L | Local scheduler; folder watch as the "something arrives" trigger |
| Ask a contact, reply link, reminders [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1597-11111) | S | Open-questions list with a drafted email or call note; answers pasted in by hand, marked as "from a person" |
| Share sheet, roles, link reach, approvals, audit [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1128-6325) | S | Export bundle (output + sources + run log) as a folder or zip |
| Library with verified mark [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1128-6356) | A | Personal library with "checked on" date and expiry |
| Upload doors, freshness, gap prompts [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1080-12359) | L | Email-in becomes a watched inbox folder |
| Ownership and credit [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1108-3422) | A | Keep "extracted by app, checked by me on date" only |
| Boards, lenses, explain-a-number [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=978-10745) | L | Live prices become imported files or optional public feeds |
| Runs, tool contracts, ongoing processes, playbooks [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=898-4663) | L | Process list reads a local job queue |
| Tools for other assistants [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=919-2685) | A | Optional local MCP server |
| Knowledge graph [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=223-10603) | L | Embedded graph store built from the user's files |
| Forensics, accounting errors, statement diff [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=351-498) | L | Unchanged |
| Chart palette preference [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=712-3662) | L | Local setting |
| Excel pane [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1170-1702) | A | Export to workbook with formulas instead of an add-in |
| Notifications inbox of filings [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=103-648) | A | Feed from watched folders and optional public sources |

### Inferences
- Account initials in the dock and collaborator avatars in headers can go; theme and settings stay.

### Gaps
- The backend frame leaves model choice and cost per file as an open question, so offline feasibility of insight generation is not settled here.

## 3. What is the visual design language?

### Takeaway
A cool-grey grained ground, translucent glass panels holding near-white cards, pill controls at 28 to 36 px, 16 px icons, one near-black primary and a single green accent. It reads as refined because type stays between 11 and 20 px, borders are 5 to 10 % black hairlines, colour is reserved for state, and radii nest by a fixed rule.

### Cited Findings

**Type**
- Inter is the interface face: chart cards specify Inter 14/20 Semi Bold titles and Inter 12/16 subtitles [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=484-420); a report note gives body Inter 15/24 in a 720 px column and an eyebrow in Inter Semi Bold 11 with +8 % tracking [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=337-498).
- Figures and page references use IBM Plex Mono, tabular [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=337-498) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1684-1100). Serif appears only in Specula reports and decks: IBM Plex Serif Medium 34 title and 19/30 lede on 1 Nov, Source Serif 4 named on 10 Nov [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=337-498) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=617-1929).
- Desktop text boxes on the newest screen are 24, 21, 18, 17, 16, 15, 13 and 12 px tall for page title, card heading, row heading, body, subtitle, counts, group labels and badge text [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287). Chart ticks, direct labels and footnotes are 11 px [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=482-421). The Excel pane uses 13/18 muted greeting and 17/22 Semi Bold heading [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1175-139). The accounting-errors refinement removes italics from formula lines [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=219-2277).

**Colour tokens** (variable definitions) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1240-5815)
- Ground: bg/grain-1 #c4c6c8, bg/grain-2 #dbdcde, bg/grain-3 #efeff0, bg/light #ffffffb2 [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287).
- Glass: surface/glass #f4f4f580; edges edge/1 #fffffff2, edge/2 #ffffff59, edge/3 #ffffffa6; highlight #ffffffe5 [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287).
- Card and field: surface/card #fafafaf2, border/card #0000000d, border/divider #e6e6e5, surface/field #ffffff8c [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287); surface/row-strong #0000000b [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1240-5815).
- Controls: control/track #0000000d, control/selected #fffffff2, control/fill-strong #ffffffe5, control/stroke #0000001a; primary/fill #151617 with primary/label #ffffff [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287).
- Text: primary #18191a, secondary #2a2c2e, muted-strong #45484a, muted #6b6e70, faint #a8abad; accent/text #12805a; text/link #2386e0 [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287).
- Tags and status: tag/neutral-bg #f0f0ef, tag/neutral-border #e3e3e2, tag/green-bg #e4f3e2, tag/green-text #3c7a37, tag/blue-bg #e8f2fc, status/negative #b3352f, kind/files-glyph #5b6876. Shadows: shadow/sm #0000000d, shadow/lg #0000001a [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1240-5815).
- Charts [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=482-421): cat-1 #1f9d6b, cat-2 #2d549a, cat-3 #c05425, cat-4 #1489ba, cat-5 #911e15, cat-6 #9a82e1, cat-7 #ad8f01, cat-8 #8e4f7f; context-1 #dcdee0, context-2 #a9abad, reference #5b5e61; sequential seq-1 to seq-8 #e4f7ed, #c5ecd7, #a2debf, #79cca4, #4cb587, #199e6e, #058057, #0b6545; positive #1f9d6b, negative #911e15, total #45484a; grid #00000014, baseline #00000038, axis text #6b6e70.

**Radius** [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=103-648)
- Panel 22 (padding 6); card in panel 16; popover and menu 16 (padding 4); menu item 12; row in card 10; composer 18; rail and dock 14 (padding 5); rail item 10; tooltip 8; tag 6 at 20 px tall; controls are full pills. Rule: inner corner = outer corner − padding, and no 2 to 4 px corners [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=103-648).

**Spacing and control sizes**
- 16 px outer margin and 16 px gaps between panels; rail 40 wide with 28 px items on a 36 px pitch; header 48; search field 36; segmented track 32 holding 28 px segments; panel title bar 44; count chip 20; filter column 272 [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287).
- File cards 130 × 158 (compact), 272 × 158 (wide), 196 × 240 (large); hover card 340 wide [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1677-6395).
- Tree rows 32, file rows 40, history items 52; composer 760 wide with a 36 px status row, 28 px option chips and a 32 px send button [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=44-7547). Plan item 36, step row 58 or 40, group header 28, live line 20 [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=205-498).
- Tables: rows 40 (reduced from 61), head 36 with 12 px muted labels, section bands 56, numbers right-aligned and tabular in 160 px columns [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=219-2277).

**Surface treatment**
- Each screen stacks a "Background · grain" layer, glass panels named "glass r22" and cards named "card r16" [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287). The frame carries a 50 % glass fill token, three white edge tokens, a 10 % large-shadow token, a near-opaque white selected-control token and a 5 % small-shadow token [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287). Blur was tuned in two calibration frames [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1-2094) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1-2121). The phone rules ask for flat fills, no drop shadows and no outlined boxes [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=617-1929).

**Icons**
- Phosphor at 16 px, swapped from Lucide on 4 Nov [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=466-1243) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=205-499); a 12 px dot grid is the live indicator [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=205-499). Company, person and file marks are neutral tiles with initials; a file format is a word, not an icon [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1543-12313).

**Components as drawn**
- Segmented control: grey track, white selected pill, text only [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287). Counts: small neutral chip after a title [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287). Filters: stacked segment tracks grouped under 11 px theme labels [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287).
- File card: white top with figure and two to four lines, dog-ear corner, coloured title strip in six tones (green, slate, blue, plum, stone, graphite) with default and hover states [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1699-3482) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1711-5220).
- Title bars: title, count chip, spacer, view switch [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-287). Company header: back arrow, bilingual name, meta row, three actions with one dark primary, tab pills with a red count [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=217-1943).
- Tool-call rows: white card, hairline dividers, a one-line title with a muted result line beneath, chevron to open [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=208-640). Status chips: 20 px tall with tinted background and matching text [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=428-498).
- Chart marks: 40 px single-series columns, 24 grouped, 28 stacked, 20 ranking rows; 2 px radius on the data end only; 2 px lines with a diamond marker at the last point; legend top-left with 10 px swatches [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=482-421).
- Empty and loading: every state renders inside the same card; skeleton bars, a thin top rail and one centred pill [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=138-1027) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=383-1179).

### Inferences
- Box heights map to Inter at default line height as roughly 20, 17, 15, 14, 13, 12, 11 and 10 px; treat these as estimates until checked in the file's text styles.
- Density comes from small type and short controls, while whitespace comes from 32 px card padding and generous row gaps, so screens stay calm with few elements.
- Colour discipline is strict: greys carry structure, green means positive or "from a person", amber means assumed or waiting, red means a break, blue is links.

### Gaps
- Blur radius, shadow offsets and grain opacity are not exposed by the tools used.
- Hex values of the six file-cover tones and the violet used for running states and older charts were not captured.
- Text layer names on the chart page list older mark sizes (24 px bars, 4 px radius) than the rendered frame; the rendered values are reported.
- Row-in-card radius is 10 on desktop and 12 in the phone rules.

## 4. How is the app shell built?

### Takeaway
A 40 px icon rail split into a navigation capsule and a bottom dock, a 48 px page header, and glass panels that split side by side; overlays reuse two shells (panel 22 and popover 16).

### Cited Findings
- Rail navigation (top capsule): logo, then Dashboard, Sector Analysis, Intelligence, General documents, Specula, Fund Intelligence, Knowledge Graph, Ask Fahed, Support. Dock (bottom capsule): Notifications, Ongoing processes with a count badge, Theme, Account initials [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-290).
- Workflow pages put a lightning item for Workflows at the top of the rail; board and sharing frames show an extra book-shaped item there [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1606-1314) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=987-105). An expanded navigation panel is 256 wide with section labels and 36 px items [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=103-822).
- A 30 Nov note replaces the badge with a progress ring and an attention dot, yet the 20 Dec cover still shows a number [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1124-21396) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-290).
- Page header: title and one-line subtitle left; segmented filter and a search field with a slash hint right [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-317). Company pages use back arrow, name, editable chip, meta row and analysis tabs [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=217-1943).
- Split views: filter column + panel; list + docked preview; workspace 296 + conversation + preview 640; chat + step canvas + side panel in the builder [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1684-1100) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=160-2410) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1606-1314). A side pane has one merged header with at most two actions, More and window controls [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1224-21095).
- Overlays: notifications and ongoing processes are dock popovers on the panel shell; menus, filters and account use the popover shell; modal = panel 22 with a card 16 inside; tooltips 8; floating bars for the board command line and the builder step tools [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=103-648) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=987-105) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1606-1314).
- Keyboard hints drawn in the file: slash for search, ⌘K for history search, ⌘J for playbooks, ⌘U for upload, J and K to step files [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1705-317) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=44-7547) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1033-18292) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1082-152) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=749-5393).

### Inferences
- A local app can keep the two-capsule rail with fewer destinations and a dock of processes, theme and settings.

### Gaps
- Window chrome for a desktop app (title bar, traffic lights) is not drawn anywhere in the file.

## 5. Which reference screenshots were saved?

### Takeaway
Twenty-six PNGs are in /home/claude/figma_refs/; the first twelve below are the most representative.

### Cited Findings
- general-documents-explore.png, 1713:4739: insight cards, charts in cards, hover card, filter column [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1713-4739).
- general-documents-open-reading.png, 1684:1100: insight list beside the PDF at the cited page [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1684-1100).
- workflows-builder.png, 1606:1314: chat, sentence steps, questions panel [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1606-1314).
- workflows-run-review.png, 1597:11288: final output with sources, timeline, versions [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1597-11288).
- tool-calls.png, 208:640: plan card, folded and open tool groups, live line [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=208-640).
- intelligence-response-flow.png, 1244:522: "how this was answered" opened [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=1244-522).
- boards.png, 987:105: full board with context bar and tiles [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=987-105).
- ontology.png, 788:25328: relationship lanes, navigator, legend [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=788-25328).
- forensics-restatement.png, 428:498: conclusion, cause chain, collapsed schedules [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=428-498).
- charts-design-system.png, 482:421: palette, rules, mark specs [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=482-421).
- overlays-radius.png, 103:648: radius scale and all overlays [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=103-648).
- task-led-document-inspection.png, 160:2410: workspace, running chat, docked preview [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode?node-id=160-2410).
- Also saved: cover-general-documents.png (1705:287), intelligence-response-components.png (1240:5815), dashboard.png (5:644), sharing.png (1131:13), uploads.png (1098:1994), document-viewer.png (381:704), accounting-errors.png (217:1943), data-room-company.png (1597:10195), operating-insights.png (136:498), specula-run.png (104:859), fund-intelligence.png (107:498), view-analysis.png (30:1985), research-notebook.png (37:1251), sector-analysis-graph.png (48:1912) [Source](https://www.figma.com/design/pTCFnLuqjVrNLKLXiuJZPM/Lameh-Light-Mode).

### Inferences
- The explore, builder, tool-calls and forensics shots together cover every recurring component.

### Gaps
- No screenshots were taken of Stakeholder requests, Excel add-in, deck templates, mobile, or company data tabs.
- The folder also holds my-cover-general-documents.png and eight s_*.jpg files that this research did not create.
