# AI financial-research workbenches and free/open data sources (state: late December 2026)

Method note: every finding below was read through web search and page fetches between 24 and 25 December 2026. Many pages came back as stored copies captured between October and December 2026, so star counts and versions carry the snapshot date shown. No repository was cloned. Vendor statements are marked "(claim)". Direct quotation is avoided; wording is paraphrase.

---

## 1. Open-source finance research tools: what each does, licence, stack, traction, local operation, data sources, distinctive features, and the gaps they leave

### Takeaway
The open-source field is large and active but tilted toward trading agents and data plumbing; only LangAlpha ships a per-turn provenance panel, only FinRobot and Kepler-style designs insist that numbers come from code, and none of the projects reviewed advertises span-level citations, claim verification, XBRL reconciliation or an exportable audit bundle. Licences moved during 2026: OpenBB's platform went from AGPL to Apache-2.0 with V5, so licence assumptions from 2024 and 2025 are out of date.

### Cited Findings

**OpenBB (Open Data Platform, Workspace, CLI)**
- OpenBB's GitHub repository now describes itself as an open data platform for analysts, quants and AI agents, with about 76.1k stars and 8.0k forks, and shows Apache License 2.0 (snapshot 6 Dec 2026) — [GitHub: OpenBB-finance/OpenBB](https://github.com/OpenBB-finance/OpenBB)
- V5 of the Open Data Platform switched every package (openbb-core, provider and extension packages, openbb-platform-api, openbb-mcp-server, openbb-cli and ODP Desktop) to Apache-2.0 via pull request #7677; V4 and earlier stay AGPL-3.0-only. The licence FAQ was last updated 29 Sep 2026 and gives no exact switch date — [OpenBB docs: licence FAQ](https://docs.openbb.co/odp/python/faqs/license)
- Apache-2.0 lets ODP be embedded in closed-source and hosted products with no commercial licence, but provider data stays under each provider's own terms — [OpenBB docs: licence FAQ](https://docs.openbb.co/odp/python/faqs/license)
- History: on 15 May 2024 OpenBB announced the move of its main repository to AGPL with a commercial-licence option for distribution or SaaS use — [OpenBB blog, 15 May 2024](https://openbb.co/blog/license-change-openbb-platform-goes-agpl/)
- Product split today: ODP (pip-installable data toolset), an ODP CLI, REST APIs and MCP servers for agents, and OpenBB Workspace as the enterprise UI — [GitHub: OpenBB-finance/OpenBB](https://github.com/OpenBB-finance/OpenBB)

**Dexter (virattt/dexter)**
- Dexter is an autonomous research agent that plans tasks, validates its own work and iterates; it runs on Bun, defaults to OpenAI, and also accepts Anthropic, Google, xAI, OpenRouter and local Ollama models. Licence: MIT — [Dexter README](https://cdn.jsdelivr.net/gh/virattt/dexter@main/README.md)
- Its fundamentals come from the Financial Datasets API (key required), with Exa or Tavily for web search — [Dexter README](https://cdn.jsdelivr.net/gh/virattt/dexter@main/README.md)
- Distinctive features: step planning, self-validation, loop detection and step limits, a JSONL scratchpad written per query under `.dexter/scratchpad/`, an eval suite with LLM-as-judge scoring tracked in LangSmith, and a WhatsApp gateway — [Dexter README](https://cdn.jsdelivr.net/gh/virattt/dexter@main/README.md)
- A May 2026 review counted 24,801 stars (3,108 gained in a week) and listed weaknesses: US-equities focus, no quote or price tools, occasional LLM arithmetic errors and possible invented context — [DEV review, ~8 May 2026](https://dev.to/andrew-ooo/dexter-review-autonomous-ai-agent-for-financial-research-24k-stars-10mg)
- Many forks exist (for example valdsab/dexter, yb235/dexter, A1pha3/dexter); none was examined — [GitHub fork example](https://github.com/valdsab/dexter)

**Minsky (deiu/minsky)**
- Two fetches (the GitHub page and the README on jsDelivr) returned a README describing a risk-first research agent for traditional markets and crypto, MIT licensed, Node 18+, LangGraph ReAct pattern, requiring xAI and Perplexity keys, with 0 stars and a clone command that points at virattt/minsky. Neither copy mentions thesis tracking, Bayesian updating, provenance or memory — [GitHub: deiu/minsky](https://github.com/deiu/minsky); [README via jsDelivr](https://cdn.jsdelivr.net/gh/deiu/minsky@main/README.md)

**LangAlpha (ginlix-ai/LangAlpha)**
- LangAlpha positions itself as a harness for agentic trading: agents research, build a thesis and can trade through Robinhood, Interactive Brokers, moomoo or Webull within set permissions. Licence: Apache 2.0. Stack: Python 3.13+, LangChain, FastAPI, a web app and desktop apps (README snapshot 10 Oct 2026) — [LangAlpha README](https://raw.githubusercontent.com/ginlix-ai/LangAlpha/HEAD/README.md)
- Self-hosting needs Docker, which starts Postgres, Redis, backend and web UI; a self-hosted install is a single local user with no sign-in. Sandboxes run on Daytona (with a key) or local Docker — [LangAlpha README](https://raw.githubusercontent.com/ginlix-ai/LangAlpha/HEAD/README.md)
- Data: Yahoo Finance and SEC EDGAR with no key; FMP with a free-tier key; optional web search via Tavily, Serper, Exa, Parallel or Bocha — [LangAlpha README](https://raw.githubusercontent.com/ginlix-ai/LangAlpha/HEAD/README.md)
- Distinctive features: programmatic tool calling (the agent writes Python that imports MCP servers as modules to save context), workspaces with an agent-maintained `agent.md`, per-user and per-workspace memory, 38 built-in skills following the Agent Skills spec, six plugin bundles, agent-drawn chart annotations (event badges, reference lines, support/resistance, trendlines, Fibonacci levels saved per symbol and timeframe), scheduled automations and price triggers, and a data-provenance layer that records provider, timestamp and a result fingerprint and shows them in a per-turn Sources panel — [LangAlpha README](https://raw.githubusercontent.com/ginlix-ai/LangAlpha/HEAD/README.md)
- An aggregator listed 1,166 stars and Apache 2.0 (snapshot undated) — [SourcePulse](https://www.sourcepulse.org/projects/27703609)

**Vibe-Trading (HKUDS)**
- Vibe-Trading turns natural-language prompts into research, backtests, alpha benchmarks and optional bounded live orders. Licence: MIT. Stack: FastAPI, React 19, Python 3.11+. A mid-2026 review counted 12,526 stars and 2,409 forks, with v0.1.9 current — [DEV review, ~June 2026](https://dev.to/andrew-ooo/vibe-trading-review-hkus-open-source-trading-agent-3bj5)
- PyPI shows 0.1.21 (18 Dec 2026) as the latest release; free keyless data sources are AKShare, yfinance, OKX and CCXT, with Tushare as an optional keyed source; the package describes 71 skills, 7 backtest engines, an MCP server (17 or 22 tools, the page is inconsistent) and Ollama support — [PyPI: vibe-trading-ai](https://pypi.org/project/vibe-trading-ai/0.1.5/)
- Distinctive features per the review: 48 agent tools, 77 skills, 29 swarm presets, 452 prebuilt alphas with an AST purity gate, walk-forward validation, a Shadow Account that mines broker CSVs for behavioural biases, and 10 broker connectors behind a five-layer safety model (mandate, kill switch, pre-trade gate, audit ledger, auto-expiry) — [DEV review](https://dev.to/andrew-ooo/vibe-trading-review-hkus-open-source-trading-agent-3bj5)
- A paper listed as published 18 Nov 2026 frames the design goal as keeping results, evidence, research history and trading authority linked, with an explicit authority gate between research and live execution — [OpenTrain paper page](https://www.opentrain.ai/papers/vibe-trading-towards-agent-native-trading--arxiv-2611.24845/)

**FinRobot and FinGPT (AI4Finance Foundation)**
- FinRobot: Apache-2.0, about 8.6k stars (snapshot 19 Dec 2026). Four generations coexist: V0 on AutoGen, V1 on the OpenAI Agents SDK, V2 "FinRobot Desktop" (PydanticAI, FastAPI, SQLite, React 19, Vite 6, Tauri/Rust; release tag desktop-v0.1.0), and a V3 DeepSeek harness in development — [GitHub: FinRobot](https://github.com/ai4finance-foundation/finrobot)
- FinRobot V2 lists seven data providers with failover (FMP, Finnhub, yfinance, SEC EDGAR, Adanos, a news aggregator, FX), generates a 13-chapter equity research report, computes valuation outputs (DCF, DDM, LBO, WACC, comps, Monte Carlo) in code while the LLM writes narrative, and runs a lead orchestrator, five pipeline agents and a bull/bear/judge debate with 56 analyst skill playbooks — [GitHub: FinRobot](https://github.com/ai4finance-foundation/finrobot)
- FinGPT: MIT, about 21k stars, last updated 25 Oct 2026 on the organisation listing (snapshot 30 Oct 2026) — [AI4Finance repositories](https://github.com/orgs/AI4Finance-Foundation/repositories)

**Fincept Terminal**
- A secondary write-up dated 21 Apr 2026 describes Fincept Terminal v4 (downloads at 4.0.2) as dual-licensed AGPL-3.0 plus commercial, built in C++20 and Qt6 with an embedded Python 3.11+ runtime, with more than 10,000 stars — [PyShine, 21 Apr 2026](https://pyshine.com/FinceptTerminal-Open-Source-Financial-Intelligence-Platform/)
- The same write-up lists over 100 data connectors (Yahoo Finance, Polygon, Kraken, HyperLiquid, DBnomics, FRED, IMF, World Bank, AkShare, Adanos, government portals), 37 agents with Ollama support, a node editor, MCP tool integration, 18 QuantLib modules, maritime and geopolitical intelligence, and 16 broker integrations — [PyShine, 21 Apr 2026](https://pyshine.com/FinceptTerminal-Open-Source-Financial-Intelligence-Platform/)

**TradingAgents (TauricResearch)**
- Apache-2.0, about 121.9k stars and 23.3k forks (snapshot 10 Nov 2026); Python on LangGraph; latest release v0.7.1 — [GitHub: TradingAgents](https://github.com/TauricResearch/TradingAgents)
- Release cadence in autumn 2026: v0.5.1 (24 Sep), v0.5.2 (29 Sep), v0.6.0 (3 Oct, HTML reports), v0.7.0 (16 Oct, ChatGPT-subscription provider) and v0.7.1 (27 Oct) — [TradingAgents releases](https://github.com/TauricResearch/TradingAgents/releases)
- Data: Yahoo Finance, SEC EDGAR with no key, FRED, Alpha Vantage, StockTwits, Reddit and Polymarket. Local models work through Ollama or any OpenAI-compatible server — [GitHub: TradingAgents](https://github.com/TauricResearch/TradingAgents)
- Distinctive features: four parallel analysts feeding a bull/bear debate, a trader plus risk team plus portfolio manager, a persistent memory log that settles past decisions and writes reflections, opt-in checkpoint resume in per-ticker SQLite, point-in-time SEC fundamentals, and reports that record the settings that produced them — [GitHub: TradingAgents](https://github.com/TauricResearch/TradingAgents); [releases](https://github.com/TauricResearch/TradingAgents/releases)

**quant-agent (filt3rr/quant-agent)**
- An MIT-licensed multi-market scanner on Python 3.13, FastAPI and SQLite that pairs eleven rule-based signal generators with a two-tier LLM pipeline (Claude or a local LM Studio model), a self-learning loop and paper trading; data from Polygon, Alpaca, Finnhub, CoinGecko and yfinance — [GitHub: filt3rr/quant-agent](https://github.com/filt3rr/quant-agent)

**Portfolio trackers**
- Ghostfolio: AGPL-3.0, about 9.6k stars (snapshot 23 Oct 2026), Angular + NestJS + Prisma on PostgreSQL and Redis, Docker self-hosting, Yahoo and CoinGecko data sources, return-on-average-investment performance, static analysis of portfolio risks, and an experimental MCP server behind a feature flag — [GitHub: Ghostfolio](https://github.com/ghostfolio/ghostfolio)
- Wealthfolio: AGPL-3.0, about 9.3k stars (snapshot 27 Oct 2026), Tauri + Rust + SQLite (Diesel) with a React front end; data stays on the device with no account; version 3.7 is referenced; it has a TypeScript addon SDK with permissions and a secrets API, a paid optional Connect service for broker and device sync, a Docker web mode with OIDC, and an iOS app — [GitHub: Wealthfolio](https://github.com/afadil/wealthfolio)
- Sure: AGPLv3, about 15.6k stars (snapshot 15 Nov 2026), Ruby with PostgreSQL and Redis; a community fork of the abandoned Maybe Finance (whose final release was v0.6.0), self-hostable with Docker, with an AI assistant and external-assistant options — [GitHub: we-promise/sure](https://github.com/we-promise/sure)
- Portfolio Performance: Eclipse-based Java desktop app started in 2012, source under EPL 1.0, with true time-weighted and internal rates of return, rebalancing, taxonomies and bank/broker statement import; its manual was updated 16 Dec 2026 — [Portfolio Performance manual](https://help.portfolio-performance.info/en/about/)

**Notable newer projects and collections**
- anthropics/financial-services: Apache-2.0, 40,137 stars, created 23 Feb 2026, last pushed 21 Sep 2026; holds 10 agents, 9 vertical plugins, about 41 skills and 11 to 12 MCP connectors — [ecosyste.ms listing](https://awesome.ecosyste.ms/projects/github.com%2Fanthropics%2Ffinancial-services)
- A curated list names further projects: virattt/ai-hedge-fund, HKUDS/AI-Trader, NoFxAiOS/nofx, TraderAlice/OpenAlice, chrisworsey55/atlas-gic, kamathhrishi/finance-agent (Q&A over earnings calls, filings and news) and ZhuLinsen/daily_stock_analysis, plus benchmarks live-trade-bench and DeepFund — [LLMQuant/awesome-trading-agents](https://github.com/LLMQuant/awesome-trading-agents)

### Inferences
- Evidence handling is thin everywhere. The strongest provenance found is LangAlpha's per-turn record of provider, timestamp and fingerprint, and Dexter's scratchpad log; both describe which tool returned what, not which sentence or XBRL fact supports which claim. No README reviewed describes click-through to an exact source span, claim-by-claim verification status, reconciliation of extracted numbers against XBRL, detection of disagreement between sources, or a signed or exportable audit record.
- Most projects aim at a trade decision (TradingAgents, Vibe-Trading, LangAlpha, quant-agent). Surveillance of an existing portfolio and verification of third-party claims are not the organising idea of any of them.
- "Runs locally" usually means "runs on your machine but calls cloud LLMs and keyed data APIs". LangAlpha needs Docker with Postgres and Redis; Dexter needs paid data and LLM keys by default. Only Wealthfolio, Portfolio Performance, Fincept and FinRobot Desktop are true desktop apps, and only Wealthfolio matches the Tauri + Rust + local SQLite + no-account pattern, but it is a tracker, not a research tool.
- Yahoo Finance through unofficial endpoints is the silent default in LangAlpha, TradingAgents, Vibe-Trading, FinRobot, Fincept, Ghostfolio and quant-agent, which leaves a terms and reliability exposure (see section 4).
- Ideas worth borrowing: LangAlpha's Sources panel, agent-drawn chart annotations and price-triggered automations; FinRobot's rule that software computes and the model narrates; TradingAgents' decision memory that later settles outcomes, and reports that embed their run settings; Vibe-Trading's authority gate and audit ledger; Dexter's JSONL scratchpad and eval harness; Wealthfolio's addon permission model and secrets API; Ghostfolio's rule-based portfolio risk checks.
- OpenBB under Apache-2.0 is now usable as an optional data sidecar without copyleft obligations, though it is Python and would run beside a Rust core.

### Gaps
- deiu/minsky could not be verified as having thesis tracking with Bayesian updates: both retrievable copies show a different, minimal README that references virattt/minsky. The copy may be stale or the repository may have changed; it needs a direct check in a browser.
- The Fincept GitHub page could not be fetched (blocked: https://github.com/Fincept-Corporation/FinceptTerminal; site error on https://github.com/Fincept-Terminal/FinceptTerminal). Licence, stars and login behaviour rest on one secondary article from April 2026; whether the app forces an account sign-in was not confirmed.
- Exact latest-release dates were not captured for OpenBB V5, Dexter, LangAlpha, Ghostfolio, Wealthfolio, Sure, FinGPT or Portfolio Performance; OSSInsight, the usual source, shut down on 4 Dec 2026 ([OSSInsight notice](https://ossinsight.io/analyze/virattt/dexter)).
- TradingAgents release dates are shown without a year on the releases page; 2026 is inferred from the repository page stating October 2026 for v0.7.1.
- The Sure page reportedly dates Maybe's halt to mid-2023, which conflicts with background knowledge that Maybe was archived in 2025; treat the date as unverified.
- "quant-agent" is ambiguous: several projects use the name (for example foligny/QuantAgent and an arXiv QuantAgent paper). Only filt3rr/quant-agent was reviewed.
- OpenBB Workspace's licence and the status of the legacy OpenBB Terminal were not confirmed on the pages read.
- Background knowledge, not verified here: Dexter uses TypeScript with Ink and LangChain; Ghostfolio's portfolio rules feature is called X-ray.

---

## 2. Commercial benchmarks: features that matter for an evidence workbench, with 2026 launches

### Takeaway
By late 2026 the commercial leaders converge on the same bundle: answers and deliverables with source-linked citations, grid extraction across many documents, always-on agents that monitor filings and events, generated Excel, Word and PowerPoint outputs, MCP and API "headless" access, shareable skills, knowledge graphs and audit trails. All of it is cloud-hosted, account-bound and sold to institutions.

### Cited Findings

**Rogo**
- Rogo raised a $160M Series D led by Kleiner Perkins on 29 Apr 2026 and serves more than 35,000 professionals at over 250 institutions; the product produces Excel models, has an audit trail and access controls, and added Felix, an agent reached by email that offers to refresh a report after each earnings release — [SiliconANGLE, 29 Apr 2026](https://siliconangle.com/2026/04/29/rogo-raises-160m-speed-financial-analysis-ai-agents/)
- Rogo bought Offset (reported 17 Mar 2026), whose agents learn how a team's financial models are structured and maintained and keep them updated; Rogo's data and model partners include LSEG, S&P Global, FactSet and PitchBook, and named users include Lazard, Moelis, Nomura and Tiger Global — [CFOtech, 17 Mar 2026](https://cfotech.com.au/story/rogo-buys-offset-to-boost-ai-agents-for-finance-pros)

**Hebbia (Matrix, Max)**
- 5 Jun 2026: Hebbia API and Hebbia MCP (query projects from Claude or ChatGPT with inline citations), Fitch, ICE and Salesforce integrations, citation markers inside generated slides, a Tick-and-Tie Agent that checks a presentation's figures page by page against a reference file, and agent run controls for reviewing sources before a run — [Hebbia, June 2026 update](https://www.hebbia.com/blog/whats-new-june-disclosure-2026)
- 26 Aug 2026: Matrix 2.0 carries analysis through to memos, decks, models and emails, shows where each number came from, and builds a human sign-off checkpoint into every workflow — [Hebbia, Matrix 2.0](https://www.hebbia.com/blog/introducing-matrix-2-0)
- 31 Aug 2026: Max (an AI teammate that also produces audio briefs and interactive dashboards), Project Intelligence search that updates as content changes, shareable and importable Skills, and integrations for Daloopa, S&P feeds, SEDAR+ filings and Outlook — [Hebbia, September 2026 update](https://www.hebbia.com/blog/whats-new-september-disclosure-2026)
- Other 2026 posts: Max introduced 30 Jul; Headless Hebbia (API plus MCP server) 1 Oct; memory, Word plugin and version history 5 Oct; team dashboards and PowerPoint/Copilot Cowork support 3 Nov; a knowledge-graph post 5 Nov — [Hebbia product blog index](https://www.hebbia.com/blog/product/)
- 2 Dec 2026: knowledge graphs that trace each connection to its source, autonomous agents in private beta that act without a prompt when new information arrives, mid-response steering, a searchable content library, an interactive Matrix inside Claude, ChatGPT and Copilot where a citation click opens the matching cell, Databricks and EQL Global (33,000+ listed companies) integrations, and custom MCP data sources — [Hebbia, December 2026 update](https://www.hebbia.com/blog/whats-new-december-disclosure-2026)

**Kepler**
- Kepler Finance (founded 2025 by former Palantir staff) pairs a deterministic computation and retrieval layer with an LLM for interpretation; each number is validated to filing, page and line item, analysts trace figures to the highlighted source line from an Excel template, and the platform logs a full audit trail. Coverage (claim): 26M+ SEC filings, 50M+ public documents, 14,000+ companies, 27 markets — [Anthropic customer article, 30 Apr 2026](https://claude.com/blog/how-kepler-built-verifiable-ai-for-financial-services-with-claude)
- Kepler's 21 May 2026 release adds that every figure on every page clicks through to its source and that a financial ontology maps analyst terms to filing line items; its 94% line-item accuracy versus 38 to 46% for general models is the company's own figure — [Business Wire, 21 May 2026](https://www.businesswire.com/news/home/20260521369696/en/)

**AlphaSense (including Tegus expert content)**
- 25 Mar 2026: custom agents built in natural language that can be scheduled, an AI interviewer that conducts expert calls and returns transcript and summary using Tegus content with MNPI protocols, PowerPoint and Excel integrations, and due-diligence workspaces that ingest data-room files — [IT Brief, 25 Mar 2026](https://itbrief.com.au/story/alphasense-adds-custom-ai-agents-for-finance-research)
- 3 Jun 2026: SuperAnalyst, an always-on agent that watches filings, earnings, expert transcripts and research around the clock and runs workflows on relevant events, keeps memory across sessions, reads and writes Excel, Word, PowerPoint and dashboards, and returns source-linked, auditable output; early access for selected enterprise customers — [GlobeNewswire, 3 Jun 2026](https://www.globenewswire.com/de/news-release/2026/06/03/3305976/0/en/alphasense-introduces-superanalyst-the-always-on-ai-agent-for-decision-grade-intelligence.html)
- August 2026: 13 due-diligence agents on Deep Research, a CIM Analyzer that writes a cited nine-section screening memo, better multi-column table extraction, bulk folder upload, a Zoom connector and calendar sync for live transcripts — [AlphaSense product updates, Aug 2026](https://help.alpha-sense.com/hc/en-us/articles/54995224793875-AlphaSense-Product-Updates-August-2026)
- Deep Research itself debuted in June 2025 — [The AI Insider, 17 Jun 2025](https://theaiinsider.tech/2025/06/17/alphasense-debuts-deep-research-ai-agent-to-automate-market-intelligence-workflows/)

**Perplexity Finance**
- Timeline from a secondary wiki: launch 15 Oct 2024; standalone dashboard Feb 2025; live earnings transcripts May 2025; SEC EDGAR filing search Jun 2025; earnings hub, price alerts and screener Jul 2025; Quartr live audio 29 Sep 2025; scheduled recurring stock reports Nov 2025; heatmap and analyst ratings Feb 2026; Plaid-linked portfolio Mar 2026; Computer for Professional Finance with 35 workflows 5 May 2026; 20+ licensed sources for licence holders Aug 2026; Personal CFO expansion to Europe 12 Nov 2026 — [AI Wiki: Perplexity Finance](https://aiwiki.ai/wiki/perplexity_finance)
- The professional version aggregates licensed data from Morningstar, PitchBook, Daloopa and Carbon Arc — [KuCoin news flash, 6 May 2026](https://www.kucoin.com/news/flash/perplexity-launches-professional-finance-version-for-financial-analysts)

**Fintool**
- Microsoft's acquisition of Fintool was reported on 20 Apr 2026; Fintool's agents answered from SEC EDGAR filings and earnings transcripts and had begun building earnings decks and cash-flow models, priced at 5 free questions then $100 a month — [kurtsh.com, 20 Apr 2026](https://kurtsh.com/2026/04/20/news-microsoft-acquires-fintool-financial-services-agent-innovator/)

**Brightwave**
- Brightwave grounds each insight in its source, added one-click citation verification (28 Jan 2026) and Excel outputs with access controls (22 Jan 2026), and ships a Report Builder, Word/PowerPoint/Excel agents, data-room research, cross-project memory, a cloud agent with its own sandboxed computer, desktop agents with permission controls, voice mode, public links and 10,000-document workspaces — [Brightwave llms.txt index](https://www.brightwave.io/llms.txt)

**Daloopa**
- Daloopa MCP exposes fundamentals for 6,500+ tickers, including guidance and non-GAAP KPIs, with every data point hyperlinked to its source document; Claude, OpenAI, Perplexity, Rogo, Microsoft 365 Copilot and Gemini Enterprise appear in its partner bar — [Daloopa MCP](https://daloopa.com/mcp)

**Quartr**
- Quartr's API covers 18,000+ companies in 65+ markets with live audio, word-by-word live transcripts, timestamped and speaker-labelled archive transcripts, slides and filings, delivered by API, MCP or Snowflake under sales-led enterprise terms — [Quartr API](https://quartr.com/api)

**Bloomberg (ASKB)**
- Bloomberg put ASKB into beta on 23 Feb 2026: parallel agents over Bloomberg data, news and research, attribution to source documents, BQL code returned for analysis, a shareable Workflow Library for re-running multi-step tasks, and user document upload — [Markets Media, 23 Feb 2026](https://www.marketsmedia.com/bloomberg-introduces-agentic-ai-to-the-terminal/)
- By 15 Oct 2026 Bloomberg was extending ASKB to all 375,000 Terminal seats, with each answer citing source and timestamp, client uploads kept segregated, and recurring jobs such as morning briefs and weekly thesis health checks named as early automation targets — [AI Weekly, 15 Oct 2026](https://aiweekly.co/alerts/bloomberg-opens-askb-agentic-ai-interface-to-all-terminal-users-with-custom)

**FactSet**
- FactSet released a Portfolio Analytics MCP in limited form on 26 Jun 2026, bringing precalculated performance, attribution and risk into agent workflows and stressing audit-friendly, book-of-record outputs — [FactSet release, 26 Jun 2026](https://investor.factset.com/news-releases/news-release-details/factset-expands-model-context-protocol-suite-portfolio-analytics)
- FactSet's first MCP announcement dates to 16 Dec 2025 — [GlobeNewswire, 16 Dec 2025](https://www.globenewswire.com/fr/news-release/2025/12/16/3206057/7768/en/FactSet-Meets-Demand-for-AI-Ready-Data-First-to-Announce-MCP-Sans-Intermediary.html)

**Legora (legal workflow benchmark)**
- Legora Workflows (25 Jun 2025) lets a lawyer state a goal and have the system plan and run multi-tool work, including building a Tabular Review, searching the web and verifying citations — [Legora, 25 Jun 2025](https://legora.com/blog/legora-workflows-the-orchestration-layer-for-legal-work)
- Legora's 2026 product page describes an agentic operating system with full audit trails of every tool call, file access and agent action, ethical walls, firm playbooks layered into agent actions, and MCP connectors — [Legora product](https://legora.com/product)

### Inferences
- The feature checklist an evidence workbench is measured against: (1) click-through from any figure to the exact source location (Kepler, Hebbia, Daloopa, Bloomberg); (2) grids across many documents (Hebbia Matrix, AlphaSense, Legora); (3) always-on monitoring with event-triggered runs (AlphaSense SuperAnalyst, Hebbia autonomous agents, Rogo Felix); (4) tick-and-tie checks of finished deliverables (Hebbia); (5) human sign-off checkpoints (Hebbia Matrix 2.0); (6) generated Office deliverables with embedded citations; (7) shareable skills and workflow libraries (Hebbia, Bloomberg, AlphaSense); (8) MCP and API access; (9) audit trails (Rogo, Kepler, Legora, FactSet).
- The Kepler pattern, deterministic retrieval and arithmetic with the model limited to interpretation and narrative, matches FinRobot's open-source rule and is the most direct architectural precedent for a verifiable workbench.
- None of these products is local, login-free or open; all depend on licensed content and enterprise contracts. The differentiator available to an open tool is custody (data and audit log stay on the analyst's machine) rather than content breadth.

### Gaps
- FactSet Mercury was not mentioned in the FactSet pages read; its current feature set is unverified.
- Palantir AIP-style workflows were not researched in this pass.
- No primary Bloomberg press release was read; ASKB facts come from trade press.
- Perplexity's timeline rests on a secondary wiki and should be spot-checked against Perplexity's changelog.
- Fintool's post-acquisition product status is unknown.
- Hebbia's and Brightwave's pages do not describe scheduled monitoring or alerting in detail; Excel add-in specifics for Rogo, Kepler and Hebbia were not confirmed.
- Pricing for all commercial tools was not collected.

---

## 3. Portfolio surveillance and claim verification: techniques, data and what is deterministic

### Takeaway
The classic forensic screens (Beneish, Altman, Piotroski, accruals) are closed-form formulas over statement line items that SEC XBRL APIs deliver for free, and entity, ownership and sanctions checks can be built from GLEIF, Wikidata and primary sanctions lists; these need no LLM. The LLM is only needed to read prose (footnotes, calls, news) and to draft explanations.

### Cited Findings
- Beneish M-score (eight variables): M = −4.84 + 0.92·DSRI + 0.528·GMI + 0.404·AQI + 0.892·SGI + 0.115·DEPI − 0.172·SGAI + 4.679·TATA − 0.327·LVGI, with −1.78 as the cut-off above which manipulation is more likely; financial institutions were excluded from the original sample — [Wikipedia: Beneish M-score](https://en.wikipedia.org/wiki/Beneish_M-score)
- Altman Z-score (1968, listed manufacturers): Z = 1.2·X1 + 1.4·X2 + 3.3·X3 + 0.6·X4 + 1.0·X5 with zones above 2.99 safe, 1.81 to 2.99 grey and below 1.81 distress; the non-manufacturer form is 6.56·X1 + 3.26·X2 + 6.72·X3 + 1.05·X4, and the emerging-market form adds a 3.25 constant with zones at 2.6 and 1.1 — [Wikipedia: Altman Z-score](https://en.wikipedia.org/wiki/Altman_Z-score)
- Piotroski F-score: nine binary tests (four profitability, three leverage/liquidity/issuance, two operating efficiency) from a 2000 paper covering 14,043 firm-years; the paper's strong group scored 8 or 9 and the weak group 0 or 1; banks and insurers need different treatment — [Ryan O'Connell Finance](https://ryanoconnellfinance.com/piotroski-f-score/)
- Benford's-law screening of financial statements using XBRL data was demonstrated by CoreFiling and highlighted by XBRL International on 15 Dec 2017; auditors use the first-digit distribution to spot possible manual manipulation — [XBRL International, 15 Dec 2017](https://www.xbrl.org/news/analytics-for-fun-and-fraud-detection/)
- The SEC's XBRL APIs return every reported fact per company (companyfacts), one concept's history (companyconcept) and one fact per filer for a period (frames), updated in near real time with under a minute of typical delay and no key — [SEC EDGAR API documentation](https://www.sec.gov/edgar/sec-api-documentation)
- The SEC's Financial Statement and Notes data sets flatten numeric and text facts from statements and notes since 2009, published monthly since November 2020, presented as filed with no accuracy guarantee — [SEC: Financial Statement and Notes data sets](https://www.sec.gov/data-research/financial-statement-notes-data-sets)
- GLEIF Level 2 records each entity's direct and ultimate accounting-consolidation parent, free and without registration through search, files and API — [GLEIF: Level 2 data](https://www.gleif.org/en/lei-data/access-and-use-lei-data/level-2-data-who-owns-whom)
- OpenSanctions consolidates sanctions and related lists (the EU file alone holds 20,411 entities, 7,883 of them targets, refreshed daily) but licenses its processed data CC BY-NC — [OpenSanctions: EU FSF dataset](https://www.opensanctions.org/datasets/eu_fsf)
- Wikidata is CC0 and offers SPARQL, REST, linked-data and dump access; it runs a Mismatch Finder channel for reporting disagreements between Wikidata and external sources — [Wikidata: Data access](https://www.wikidata.org/wiki/Wikidata:Data_access)
- Commercial precedents for verification features: Hebbia's Tick-and-Tie Agent cross-checks deck figures against a reference file; Kepler runs idempotent skills such as segment-revenue reconciliation in deterministic code; Daloopa tracks company guidance as data — [Hebbia, June 2026](https://www.hebbia.com/blog/whats-new-june-disclosure-2026); [Anthropic on Kepler](https://claude.com/blog/how-kepler-built-verifiable-ai-for-financial-services-with-claude); [Daloopa MCP](https://daloopa.com/mcp)
- Open-source precedents: FinRobot computes valuation numbers in code; TradingAgents uses point-in-time SEC fundamentals; Ghostfolio runs static rule checks on a portfolio — [FinRobot](https://github.com/ai4finance-foundation/finrobot); [TradingAgents](https://github.com/TauricResearch/TradingAgents); [Ghostfolio](https://github.com/ghostfolio/ghostfolio)

### Inferences
Deterministic, no LLM required:
- Beneish M, Altman Z (all variants), Piotroski F, Sloan-style accrual ratios and Benford first-digit tests, computed from companyfacts with an explicit tag map and a "not applicable to financials" guard.
- Restatement detection by diffing the same concept and period across successive filings in companyfacts (a later filing reporting a different value for an earlier period), plus form-type signals from the submissions feed (amended annual and quarterly reports, late-filing notices, and 8-K item codes for non-reliance and auditor change).
- XBRL reconciliation: check a claimed figure against the tagged fact (value, unit, period, scale), check statement arithmetic (subtotals, balance-sheet identity, cash-flow roll-forward) and compare a company's fact with the frames cross-section for peer outliers.
- Guidance-versus-actual tracking once guidance is captured as structured ranges: comparing a stored range with the later reported fact is arithmetic.
- Entity resolution and graphs: ticker to CIK to LEI to FIGI joins, GLEIF parent chains, Wikidata subsidiary and officer links.
- Sanctions screening by normalised and fuzzy name matching against OFAC, EU and UN lists, with ownership roll-up through GLEIF parents.
- Disagreement detection for numbers: the same metric from two sources (for example XBRL versus a price-data vendor's fundamentals) compared with tolerance and unit checks.
- Filing-to-filing text diffs of footnotes and risk factors at paragraph level (a plain diff; no model needed to detect that text changed).

LLM-assisted (model reads, code decides):
- Extracting claims and guidance ranges from prose and transcripts into structured records; classifying related-party disclosures; judging whether a changed footnote is material; adverse-media triage over GDELT or RSS hits; tracking management statements across calls; explaining why two sources disagree.

Design consequence: store every extracted claim with its source span and let deterministic checks set the verification status, so the model never grades its own numbers.

### Gaps
- Form 8-K item numbers for non-reliance on prior financials (4.02) and auditor change (4.01), the Sloan accrual definition, the five-variable Beneish variant and the private-firm Altman Z' coefficients are background knowledge; no primary source was fetched for them.
- No source was found quantifying detection accuracy of these screens on recent data.
- EDGAR full-text search coverage and endpoint were not confirmed on the SEC pages read.
- OpenCorporates as a graph source is constrained by proprietary API terms (section 4); beneficial-ownership registers were not researched.
- Open tooling for XBRL calculation validation (for example Arelle) was not researched.

---

## 4. Free and open data sources: base URL, key, limits, terms, coverage and freshness

### Takeaway
US federal, EU statistical and identifier sources (SEC, Treasury, FDIC, GLEIF, OpenFIGI, ECB, Eurostat, IMF, BIS, Wikidata, GDELT) can be called from a desktop app with no account; exchange websites (HKEX, ASX), SEDAR+ and Google News forbid automated use; "free" market-data tiers are keyed, small and restricted to personal or internal use, which fits a bring-your-own-key model and nothing else.

### Cited Findings

**United States: filings, banking, macro**
- SEC EDGAR fair access: at most 10 requests per second per user across all machines, with a declared User-Agent that identifies the requester and a contact email; excess traffic may be rate-limited or IP-blocked, and unclassified bots are not allowed — [SEC: Accessing EDGAR data](https://www.sec.gov/os/accessing-edgar-data); [SEC developer resources](https://www.sec.gov/developer)
- SEC data APIs need no key: `https://data.sec.gov/submissions/CIK##########.json`, `/api/xbrl/companyconcept/…`, `/api/xbrl/companyfacts/CIK##########.json` and `/api/xbrl/frames/…`; submissions lag under a second and XBRL under a minute; `companyfacts.zip` and `submissions.zip` are rebuilt nightly around 3 a.m. ET; data.sec.gov does not support CORS — [SEC EDGAR API documentation](https://www.sec.gov/edgar/sec-api-documentation)
- EDGAR also offers daily and quarterly index files from 1994 Q3, per-day filing archives, RSS feeds for latest filings filterable by company or form, and ticker-to-CIK JSON files — [SEC: Accessing EDGAR data](https://www.sec.gov/os/accessing-edgar-data); [SEC developer resources](https://www.sec.gov/developer)
- FDIC BankFind Suite API covers institutions, locations, history, summary, failures, Summary of Deposits, financials and demographics; keys are not currently required — [FDIC BankFind API docs](https://api.fdic.gov/banks/docs/)
- FINRA's API platform offers a public credential type for publicly available equity and fixed-income data; fee and limit details sit on separate pages — [FINRA developer: public fees](https://developer.finra.org/fees/public)
- FRED requires a registered key; apps must show FRED's non-endorsement notice and link its terms; third-party copyrighted series need the owner's permission beyond personal use; no numeric rate limit is published — [FRED API terms of use](https://fred.stlouisfed.org/docs/api/terms_of_use.html)
- BLS: unregistered v1 allows 25 queries a day (25 series, 10 years each); registered v2 allows 500 a day (50 series, 20 years), with annual key renewal; both cap at 50 requests per 10 seconds — [BLS API FAQ](https://www.bls.gov/developers/api_faqs.htm)
- Treasury Fiscal Data, FDIC, CFPB and SEC need no key; FRED, BEA, Census, USPTO and the shared data.gov key are free keys — [us-gov-open-data-mcp key guide](https://lzinga.github.io/us-gov-open-data-mcp/guide/api-keys)

**Europe and UK**
- filings.xbrl.org (ESEF and other XBRL filings): JSON:API at `https://filings.xbrl.org/api` with `/filings`, `/entities` and `/validation_messages`, plus yearly static index files; free, no key, no stated limit; users are asked to send a contact User-Agent and use conditional requests; the operator may change or withdraw the API and states no open data licence — [filings.xbrl.org API docs](https://filings.xbrl.org/docs/api)
- UK Companies House API: 600 requests per five minutes per application, HTTP 429 beyond that, bans possible for repeated abuse, higher limits on request — [Companies House: rate limiting](https://developer-specs.company-information.service.gov.uk/guides/rateLimiting)
- FCA National Storage Mechanism: free search, document download and CSV export at data.fca.org.uk; a new interface launched in October 2026; a bulk API is planned as part of the future FCA MIRA service but not yet available — [FCA: National Storage Mechanism](https://www.fca.org.uk/markets/primary-markets/regulatory-disclosures/national-storage-mechanism)
- ECB Data Portal: SDMX 2.1 REST service with retrieval and discovery modes — [ECB Data Portal API overview](https://data.ecb.europa.eu/help/api/overview)
- Eurostat: free programmatic access through SDMX 2.1, SDMX 3.0 and a JSON-stat Statistics API under `https://ec.europa.eu/eurostat/api/dissemination/`, no key mentioned, datasets refreshed twice daily at 11:00 and 23:00 CET — [Eurostat API introduction](https://ec.europa.eu/eurostat/en/web/user-guides/data-browser/api-data-access/api-introduction)

**Asia-Pacific, Canada, India**
- EDINET (Japan) API v2 needs a key obtained by creating an account with phone-based multi-factor verification, passed as a `Subscription-Key` parameter; two endpoints (document list, document retrieval) return main documents, PDFs, attachments, English files or CSV converted from XBRL — [EDINET DB explainer](https://edinetdb.jp/blog/edinet-api-key-vs-edinet-db-api-key); [Japan e-Gov API catalogue](https://api-catalog.e-gov.go.jp/info/en/apicatalog/view/33)
- SEDAR+ (Canada) terms, last updated 28 Apr 2023, prohibit automated reproduction of multiple items, robots and scrapers, building or storing databases of the public information, commercialisation and mass distribution — [CSA systems terms of use](https://systems.securities-administrators.ca/?p=4978)
- ASX terms bar spiders, scrapers and robots without written consent and allow market announcements only for private, non-commercial use — [ASX terms of use](https://www.asx.com.au/legals/terms-of-use)
- HKEX terms prohibit text and data mining, web scraping (explicitly including AI training), bots, redistribution and derivative databases without written permission — [HKEX terms of use](https://www.hkex.com.hk/Global/Exchange/Terms-of-Use)
- SGX runs a separate DataDirect service with its own terms — [SGX DataDirect terms](https://www.datadirect.sgx.com/Terms)
- NSE India publishes terms of use, a data policy and a page titled for an NSE MCP offering, but the site was geo-blocked during this research — [NSE terms (blocked)](https://www.nseindia.com/nse-terms-of-use); [NSE MCP page (blocked)](https://www.nseindia.com/nse-mcp)

**Gulf**
- Saudi CMA Open Data Library: nine datasets (supervised institutions, annual statistical appendix, quarterly bulletins on equities, sukuk and bonds, funds, governance, offerings, capital-market institutions, fintech) in XML, JSON, CSV and Excel, an Open Data API documented at opendataapi.cma.gov.sa/swagger, reuse allowed with source attribution and no distortion — [CMA open data](https://cma.gov.sa/en/AboutCMA/ResearchAndReports/opendata/Pages/default.aspx)
- SAMA's open data portal offers public datasets in several formats with an API service and also publishes on the national platform data.gov.sa — [SAMA open data summary](https://www.sama.gov.sa/en-US/Publications/EconomicReports/Pages/Summary.aspx)
- GASTAT's dissemination policy makes its website the official channel, synchronised with the national Open Data Platform — [GASTAT dissemination policy](https://stats.gov.sa/en/w/policies-of-saudi-arabia-s-statistics-dissemination-1)

**Identifiers, entities, sanctions**
- GLEIF LEI data is CC0; users must not imply GLEIF endorsement or misuse the trademark, and data is provided as is — [GLEIF LEI data terms of use](https://www.gleif.org/en/meta/lei-data-terms-of-use)
- OpenFIGI v3 at api.openfigi.com is free and open; without a key: 25 mapping requests a minute (10 jobs each) and 5 search/filter requests a minute; with a free key: 250 and 20 a minute (100 jobs each) — [OpenFIGI API documentation](https://www.openfigi.com/api/documentation)
- OpenCorporates: since 1 Aug 2023 officers, owners, filings and registry links need a registered login; the site is free for personal and public-benefit use; the self-serve API terms (updated 9 Sep 2026) grant an internal-use licence only, cap calls at 5 per second, forbid passing API data to third parties and forbid third-party products that depend on the API — [OpenCorporates access changes](https://knowledge.opencorporates.com/knowledge-base/website-data-access-changes/); [OpenCorporates self-serve API terms](https://opencorporates.com/legal-information/self-service-api-terms-of-service/)
- OpenSanctions data is CC BY-NC 4.0; commercial licences are quoted individually and the hosted API is billed per query — [OpenSanctions licensing](https://www.opensanctions.org/licensing/)
- OpenSanctions bulk data needs no sign-up for non-commercial use; any use inside a for-profit business, including compliance screening, needs a licence; free API keys go to journalists, nonprofits and affiliated academics; the API can be self-hosted — [OpenSanctions: free and non-commercial use](https://www.opensanctions.org/docs/commercial/exemption/)
- OFAC Sanctions List Service publishes the SDN and consolidated non-SDN lists, custom datasets, delta files and an API — [OFAC Sanctions List Service](https://ofac.treasury.gov/sanctions-list-service); [SLS site](https://sanctionslist.ofac.treas.gov/Home/static/index.html)
- The EU consolidated financial sanctions file is published as XML by the Commission (DG FISMA) at webgate.ec.europa.eu with a token parameter in the URL; the Official Journal remains the only authentic text — [OpenSanctions: EU FSF source notes](https://www.opensanctions.org/datasets/eu_fsf)
- Wikidata: CC0, attribution requested; clients should send a descriptive User-Agent, gzip, and back off on HTTP 429 per Retry-After — [Wikidata: Data access](https://www.wikidata.org/wiki/Wikidata:Data_access)

**International macro**
- IMF data API: throttle to 10 requests per 5 seconds per IP — [IMF data help: API](https://datahelp.imf.org/knowledgebase/articles/630877-api)
- World Bank: Indicators API v1 is retired, v2 is current; datasets fall under the Bank's dataset terms of use — [World Bank developer overview](https://datahelpdesk.worldbank.org/knowledgebase/articles/889386-developer-portal-overview)
- BIS statistics may be used freely with attribution; a commercial product may include them only if that adds no charge for users; APIs are as-is and monitored — [BIS: permitted use of statistics](https://www.bis.org/terms_statistics.htm)
- DBnomics passes through each provider's licence, publishes aggregated datasets under ODbL, refreshes most sources daily and will not redistribute paid or non-redistributable data — [DBnomics legal terms](https://docs.db.nomics.world/legal-terms/); [DBnomics FAQ](https://docs.db.nomics.world/faq/)

**Prices**
- Yahoo Finance has had no official API since 2017; yfinance (Apache licence) calls Yahoo's public web endpoints, is unaffiliated, and its README points to Yahoo's terms and to personal use only — [yfinance README](https://raw.githubusercontent.com/ranaroussi/yfinance/main/README.md); [Python in Plain English, 4 Nov 2026](https://python.plainenglish.io/yahoo-finance-api-in-2026-is-there-still-an-official-api-633d2b89a85d)
- Stooq serves CSV from `https://stooq.com/q/d/l/` and bulk archives at `https://stooq.com/db/h/`; a directory entry says that since early 2026 a key obtained through a CAPTCHA is required, and reports conflict on daily quotas — [APIs.io: Stooq](https://apis.io/providers/stooq/)
- Alpha Vantage free tier: 25 requests a day; paid from $49.99 a month — [Alpha Vantage premium](https://www.alphavantage.co/premium)
- Twelve Data Basic: 8 credits a minute and 800 a day, licensed for internal non-display use and not for commercial use — [Twelve Data pricing](https://twelvedata.com/pricing.md)
- Free-tier figures gathered by a November 2026 survey: FMP 250 calls a day, EODHD 20 a day, Finnhub 60 a minute, Massive 5 a minute — [Geekflare, 13 Nov 2026](https://geekflare.com/guides/best-financial-data-mcp-servers/)
- Polygon.io now trades as Massive (pricing page redirected by 11 Sep 2026); free plan is 5 calls a minute with end-of-day data, about two years of history, same keys and endpoints — [APICostCalc, 12 Sep 2026](https://apicostcalc.com/blog/polygon-massive-rebrand-api-pricing.html); [QVeris, 9 Mar 2026](https://qveris.ai/guides/free-financial-api-comparison/?lang=en)
- Tiingo Basic and Power accounts are personal/internal only with no redistribution; software whose users supply their own Tiingo token and which does not distribute data needs no licence — [Tiingo documentation](https://www.tiingo.com/documentation/)
- Nasdaq Data Link: anonymous use is 50 calls a day (20 per 10 minutes, shared); a free key allows 50,000 a day, 2,000 per 10 minutes and one concurrent call — [Nasdaq Data Link rate limits](https://docs.data.nasdaq.com/docs/rate-limits-1)
- CoinGecko keyless API at `https://api.coingecko.com/api/v3` allows roughly 5 calls a minute from a shared IP pool, requires attribution when data is displayed and is not recommended for production; a free Demo key raises limits — [CoinGecko keyless API](https://docs.coingecko.com/docs/keyless-public-api.md)

**News, events, calls, alternative data**
- GDELT datasets are free for unlimited academic, commercial or government use and may be redistributed, provided the GDELT Project is cited and linked; coverage runs from 1979 in over 100 languages — [GDELT: about](https://www.gdeltproject.org/about.html)
- Google News terms (dated 2006) limit use to personal, non-commercial display and bar robots and reformatting of results — [Google News terms](https://www.google.com/intl/en_us/terms_google_news.html)
- Common Crawl's news crawl continuously releases WARC files built with StormCrawler — [Common Crawl: news crawl](https://commoncrawl.org/news-crawl)
- Earnings-call content: Quartr licenses live audio and transcripts commercially; Seeking Alpha publishes about 4,500 call transcripts per season free to read without stating reuse terms — [Quartr API](https://quartr.com/api); [Seeking Alpha transcripts](https://about.seekingalpha.com/transcripts)
- USPTO: PatentsView moved to the Open Data Portal on 20 Mar 2026, and from 18 Jun 2026 the portal requires a USPTO.gov account — [USPTO notice on PatentsView](https://www.uspto.gov/subscription-center/2026/patentsview-migrating-uspto-open-data-portal-march-20); [USPTO registration notice](https://www.uspto.gov/subscription-center/2026/uspto-open-data-portal-require-registration-access-beginning-june-18-2026)
- EPO Open Patent Services is free up to 4 GB a week — [EPO fair use charter](https://epo.org/en/service-support/ordering/fair-use)
- UN Comtrade: keyless preview is limited to 500 records and one call a second; a free registered key gives 500 calls a day and 100,000 records per call — [UN Comtrade subscriptions](https://comtradewiki.azurewebsites.net/?p=78)
- OpenSky Network REST API at `https://opensky-network.org/api`: OAuth2 client credentials only; daily credits of 400 anonymous, 4,000 registered and 8,000 for active feeders; anonymous users get current state vectors at 10-second resolution; history is limited to one hour for states and 30 days for tracks — [OpenSky REST API docs](https://openskynetwork.github.io/opensky-api/rest.html)
- OpenSky is a Swiss non-profit whose data is free for academic and government research, with commercial licences sold separately — [Wikipedia: OpenSky Network](https://en.wikipedia.org/wiki/OpenSky_Network)

### Inferences
- Because data.sec.gov has no CORS support and requires a custom User-Agent, SEC calls must originate in the Rust backend, not the webview; the User-Agent contact should be supplied by the user at first run instead of shipping one shared identity.
- XBRL coverage outside the US is uneven: filings.xbrl.org gives ESEF filings without a key, the UK has search but no bulk API yet, Japan needs a personal key, and Canada, Hong Kong and Australia prohibit automated collection, so those markets should be handled by user-initiated document import.
- For Gulf markets the only clearly reusable machine-readable sources found are aggregate statistics (CMA, SAMA, GASTAT); issuer-level filings from Saudi Exchange and other Gulf exchanges remain manual import until terms are confirmed.
- USD conversion can run on ECB reference rates or FRED series; both are in the keyless or free-key tiers.

### Gaps
- Blocked or failed fetches: Saudi Exchange legal notice (https://www.saudiexchange.sa/wps/portal/saudiexchange/hidden/legal_notice?locale=en), ESMA registers (https://www.esma.europa.eu/databases-and-registers), NSE terms and NSE MCP (geo-blocked redirect to nseindia.in), OECD API guidance (page truncated). Terms for these are unverified.
- Not researched: BSE, MCA (India), other Gulf exchanges (ADX, DFM, QSE, Boursa Kuwait, Bahrain Bourse, MSX), UN Security Council list download terms, Census and BEA limits, Common Crawl terms of use, Finnhub's own terms, FMP and EODHD terms, Yahoo's actual terms text, RSS terms of individual regulators.
- Background knowledge not verified in this pass: ECB entry point `https://data-api.ecb.europa.eu/service`; World Bank base `https://api.worldbank.org/v2` with CC BY 4.0 data; GLEIF API base `https://api.gleif.org/api/v1` with a 60-requests-per-minute limit; EDINET base `https://api.edinet-fsa.go.jp/api/v2`; EDGAR full-text search at `https://efts.sec.gov/LATEST/search-index` covering 2001 onward; Eurostat reuse under CC BY 4.0; Wikidata SPARQL endpoint `https://query.wikidata.org/sparql` with a 60-second timeout; Companies House requires a free API key; OpenSanctions' yente server is MIT licensed; ESAP (European Single Access Point) timing.
- Legal status of transcribing a company's own IR webcast locally for private research was not sourced.
- Stooq's 2026 CAPTCHA-key requirement comes from a third-party directory that contradicts itself on quotas.

---

## 5. Which sources allow direct calls and local caching, and sensible default tiers

### Takeaway
A workable zero-key default is SEC EDGAR, GLEIF, OpenFIGI, filings.xbrl.org, ECB, Eurostat, IMF, BIS, World Bank, Treasury, FDIC, OFAC and EU sanctions lists, Wikidata and GDELT; market prices have no clean keyless source, so prices should be a bring-your-own-key tier with Yahoo or Stooq as an opt-in the user switches on knowingly.

### Cited Findings
- Explicitly permissive for reuse: GLEIF (CC0) — [GLEIF terms](https://www.gleif.org/en/meta/lei-data-terms-of-use); Wikidata (CC0) — [Wikidata data access](https://www.wikidata.org/wiki/Wikidata:Data_access); GDELT (unlimited use and redistribution with citation) — [GDELT about](https://www.gdeltproject.org/about.html); BIS (free with attribution, no extra charge in commercial products) — [BIS terms](https://www.bis.org/terms_statistics.htm); Saudi CMA (reuse with source named) — [CMA open data](https://cma.gov.sa/en/AboutCMA/ResearchAndReports/opendata/Pages/default.aspx)
- Free automated access with etiquette rules: SEC (10 requests a second, declared User-Agent) — [SEC](https://www.sec.gov/os/accessing-edgar-data); filings.xbrl.org (contact User-Agent, conditional requests) — [filings.xbrl.org](https://filings.xbrl.org/docs/api); OpenFIGI (25 a minute keyless) — [OpenFIGI](https://www.openfigi.com/api/documentation); IMF (10 per 5 seconds) — [IMF](https://datahelp.imf.org/knowledgebase/articles/630877-api)
- Keyed but friendly to a user-supplied key: Tiingo states that software whose users bring their own token and which does not distribute data needs no licence — [Tiingo documentation](https://www.tiingo.com/documentation/); FRED requires apps built for others to show its terms link and notice — [FRED terms](https://fred.stlouisfed.org/docs/api/terms_of_use.html)
- Restricted to non-commercial or internal use: OpenSanctions data (CC BY-NC; business use needs a licence) — [OpenSanctions exemption page](https://www.opensanctions.org/docs/commercial/exemption/); Twelve Data Basic (not for commercial use) — [Twelve Data](https://twelvedata.com/pricing.md); OpenSky (research use, commercial licence separate) — [Wikipedia: OpenSky](https://en.wikipedia.org/wiki/OpenSky_Network)
- Forbidding scraping, databases or redistribution: SEDAR+ — [CSA terms](https://systems.securities-administrators.ca/?p=4978); HKEX — [HKEX terms](https://www.hkex.com.hk/Global/Exchange/Terms-of-Use); ASX — [ASX terms](https://www.asx.com.au/legals/terms-of-use); Google News — [Google News terms](https://www.google.com/intl/en_us/terms_google_news.html); OpenCorporates API (no third-party product may depend on it) — [OpenCorporates API terms](https://opencorporates.com/legal-information/self-service-api-terms-of-service/)

### Inferences
Tier 0, works out of the box with zero keys (user's own machine calls the source, results cached locally):
- Filings and fundamentals: SEC submissions, companyfacts, frames, RSS and nightly bulk ZIPs; filings.xbrl.org for ESEF.
- Identity and ownership: GLEIF (Level 1 and 2), OpenFIGI keyless, Wikidata.
- Sanctions: OFAC SLS and the EU consolidated file fetched from the primary publishers (not through OpenSanctions, whose licence excludes fund and business use).
- Macro: ECB, Eurostat, IMF, BIS, World Bank, US Treasury Fiscal Data, FDIC, BLS v1 (25 queries a day), DBnomics as a fallback aggregator.
- News and events: GDELT, regulator and exchange RSS feeds, SEC latest-filings RSS.
- Gulf aggregates: Saudi CMA open data API.
- Low-volume extras: CoinGecko keyless (about 5 calls a minute, attribution shown), UN Comtrade preview, OpenSky anonymous, Nasdaq Data Link anonymous (50 calls a day).

Tier 1, bring your own free key (stored in the OS keychain, never bundled):
- FRED, BLS v2, BEA, Census, Companies House, EDINET, OpenFIGI key, USPTO account, EPO OPS, UN Comtrade key, OpenSky registered, FINRA public credential.
- Prices and fundamentals: Tiingo, Alpha Vantage (25 a day), Twelve Data (800 a day), Finnhub, FMP, EODHD, Massive (5 a minute), CoinGecko Demo, Nasdaq Data Link.

Tier 2, opt-in with a warning, or manual import only:
- Yahoo unofficial endpoints and Stooq (terms and stability risk; off by default, personal-use notice).
- OpenSanctions bulk data (toggle that states non-commercial only, or a field for the user's licence).
- SEDAR+, HKEX, ASX, NSE, Saudi Exchange, Google News: no automated collection; support user-downloaded PDFs and files dropped into the workbench.
- OpenCorporates: link out; do not make features depend on its API.

Caching posture: keep caches per user on disk, never ship prefetched vendor data in the installer, honour each source's attribution text in the UI and in exported reports, and record source URL, retrieval time and content hash for every cached object so reports stay auditable.

### Gaps
- No lawyer-grade reading of any terms was done; "allowed" here means the published terms read in this pass do not prohibit a user's own client calling the source and caching for that user.
- Whether an open-source app shipping without a key violates any keyed provider's terms was confirmed only for Tiingo.
- Redistribution of derived metrics (for example scores computed from vendor prices) in shared reports was not analysed per provider.

---

## 6. Emerging directions to design for at the end of 2026

### Takeaway
MCP has become the standard delivery channel for both free and licensed financial data, skills collections are multiplying around the Agent Skills format, vendors are shipping always-on, voice and computer-using agents, and regulators (FINRA in the US, ESMA in the EU) are converging on logs of prompts and outputs, model-version tracking, human review and reconstructable agent action chains.

### Cited Findings

**MCP servers for finance data**
- A November 2026 survey lists provider-run servers: FMP (free key, up to 28 tools), Alpha Vantage (about 120 tools, hosted or open-source local), Massive (3 tools), EODHD (72 tools), Twelve Data, Finnhub (70 tools), TradingView (35 tools, paid plan), Financial Datasets (open-source server, no free plan), SEC-API.io (third party; the SEC runs no MCP server), an official FRED server from the St. Louis Fed (hosted, 5 tools, no API key), CoinGecko (keyless server; SDK code Apache-2.0) and FactSet (23 tools, subscription) — [Geekflare, 13 Nov 2026](https://geekflare.com/guides/best-financial-data-mcp-servers/)
- Licensed-data servers verified on 21 Dec 2026: FinancialFilings (filings from 69 markets; MIT-licensed server, free account with 500 credits a month), Quartr (with Pro subscription), S&P Global/Kensho, FactSet, LSEG, Moody's, Morningstar (earlier public repo archived), and a Bloomberg Enterprise MCP inside Data License Plus — [FinancialFilings survey, 21 Dec 2026](https://financialfilings.com/financial-data-mcp-servers/)
- Open-source servers: openbb-mcp-server (Apache-2.0 with ODP V5) — [OpenBB licence FAQ](https://docs.openbb.co/odp/python/faqs/license); LLMQuant/data-mcp, alpacahq/alpaca-mcp-server, financial-datasets/mcp-server — [awesome-trading-agents](https://github.com/LLMQuant/awesome-trading-agents); us-gov-open-data-mcp (MIT, covers Treasury, FRED, BLS, BEA, Census, SEC, FDIC and more) — [us-gov-open-data-mcp](https://lzinga.github.io/us-gov-open-data-mcp/guide/api-keys); mcp-edgar on PyPI (SEC EDGAR, FRED, ETF and index data) — [PyPI: mcp-edgar](https://pypi.org/project/mcp-edgar); Ghostfolio's experimental MCP — [Ghostfolio](https://github.com/ghostfolio/ghostfolio)
- Research platforms now expose themselves as MCP servers and consume customer-run ones: Hebbia MCP and custom MCP data sources — [Hebbia, December 2026](https://www.hebbia.com/blog/whats-new-december-disclosure-2026); Daloopa MCP — [Daloopa](https://daloopa.com/mcp)

**Skills collections and marketplaces**
- Anthropic's open-source financial-services plugins (core financial analysis, investment banking, equity research, private equity, plus LSEG and S&P Global partner plugins) install as a marketplace and bundle connectors for Daloopa, Morningstar, S&P Global, FactSet, Moody's, MT Newswires, Aiera, LSEG, PitchBook, Chronograph and Egnyte; plugins are plain Markdown and JSON that firms edit — [Claude docs: financial services plugins](https://claude.com/docs/office-agents/fsi-plugins)
- Community skill packs include tradermonty/claude-trading-skills and himself65/finance-skills — [awesome-trading-agents](https://github.com/LLMQuant/awesome-trading-agents)
- Skill registries index finance skills from these repositories — [skills.sh listing](https://www.skills.sh/anthropics/financial-services-plugins); [Tessl registry listing](https://tessl.io/registry/skills/github/HKUDS/Vibe-Trading)
- Skills counts inside tools: LangAlpha 38, Vibe-Trading 71 to 77, FinRobot 56; Hebbia lets teams share skills and import skills from other platforms — [LangAlpha README](https://raw.githubusercontent.com/ginlix-ai/LangAlpha/HEAD/README.md); [Vibe-Trading on PyPI](https://pypi.org/project/vibe-trading-ai/0.1.5/); [FinRobot](https://github.com/ai4finance-foundation/finrobot); [Hebbia, September 2026](https://www.hebbia.com/blog/whats-new-september-disclosure-2026)

**Local-first positioning**
- Wealthfolio markets local storage with no cloud database and no account — [Wealthfolio](https://github.com/afadil/wealthfolio)
- Local model support via Ollama or OpenAI-compatible servers is now common: Dexter, TradingAgents, Vibe-Trading, Fincept — [Dexter README](https://cdn.jsdelivr.net/gh/virattt/dexter@main/README.md); [TradingAgents](https://github.com/TauricResearch/TradingAgents); [Vibe-Trading on PyPI](https://pypi.org/project/vibe-trading-ai/0.1.5/); [PyShine on Fincept](https://pyshine.com/FinceptTerminal-Open-Source-Financial-Intelligence-Platform/)

**Voice, email and computer-use agents**
- AlphaSense's AI interviewer conducts expert calls; Brightwave has voice mode, a cloud agent with its own computer and permissioned desktop agents; Hebbia's Max produces audio briefs; Rogo's Felix works over email; Perplexity shipped Computer for Professional Finance — [IT Brief on AlphaSense](https://itbrief.com.au/story/alphasense-adds-custom-ai-agents-for-finance-research); [Brightwave index](https://www.brightwave.io/llms.txt); [Hebbia, September 2026](https://www.hebbia.com/blog/whats-new-september-disclosure-2026); [SiliconANGLE on Rogo](https://siliconangle.com/2026/04/29/rogo-raises-160m-speed-financial-analysis-ai-agents/); [AI Wiki: Perplexity Finance](https://aiwiki.ai/wiki/perplexity_finance)

**Regulatory expectations**
- FINRA's 2026 oversight report (released 9 Dec 2025) flags agent risks: acting beyond intended authority, multi-step chains that are hard to reconstruct, unintended retention of sensitive data, weak domain knowledge and misaligned incentives; suggested practices include human-in-the-loop review, logs of prompts and outputs, tracking which model version was used and when, monitoring agent access, and tracking agent actions and decisions — [Debevoise summary, 12 Dec 2025](https://www.debevoise.com/insights/publications/2025/12/finras-2026-regulatory-oversight-report-continued)
- ESMA's public statement of 30 May 2024 tells firms using AI for retail investment services to meet existing MiFID II organisational, conduct and best-interest duties — [ESMA, 30 May 2024](https://esma.europa.eu/press-news/esma-news/esma-provides-guidance-firms-using-artificial-intelligence-investment-services)
- On 1 Dec 2026 ESMA announced a 2027 Common Supervisory Action on AI in investment services covering AI tools that support investment decisions, governance and accountability (including third-party technology), and investor protection (output reliability, human oversight, safeguards against misleading output); record keeping under MiFID II Article 16(6) features in the scenarios — [PwC Legal alert, December 2026](https://legal.pwc.de/content/services/regcore-client-alert/pwc-legal-client-alert-beyond-the-ai-policy-esmas-2027-common-supervisory-action-and-what-it-means-for-investment-services.pdf)
- EU AI Act: the Digital Omnibus political agreement of 6 May 2026 moves stand-alone high-risk obligations to 2 Dec 2027 and product-embedded ones to 2 Aug 2028, while Article 50 transparency duties stay at 2 Aug 2026 with a watermarking grace period to 2 Dec 2026 for systems already on the market; as of 27 May 2026 the deal was provisional — [Gibson Dunn, 27 May 2026](https://www.gibsondunn.com/eu-ai-act-omnibus-agreement-postponed-high-risk-deadlines-and-other-key-changes/)

### Inferences
- Design for MCP in both directions: consume user-configured MCP servers as data connectors (including licensed ones the user already pays for) and expose the local evidence store as an MCP server so other agents can query cited facts.
- Adopt the Agent Skills file format for research procedures so community skill packs can be imported, but gate skills behind a permission model like Wealthfolio's addon permissions.
- The regulatory items map directly to product features: an append-only run log (prompt, model and version, tool calls, sources, outputs, timestamps), explicit human approval states on every claim and report, and an export that reconstructs how a report was produced.
- AI-generated report content should carry a visible AI-assistance label to stay ahead of Article 50-style transparency duties.

### Gaps
- FINRA's and ESMA's primary documents were read only through law-firm summaries and a press page; SEC, FCA, SAMA, CMA and DFSA positions on AI-generated research were not researched.
- Whether the Digital Omnibus was formally adopted after May 2026 was not confirmed.
- Licences of several provider-run MCP servers are not stated in the surveys read.
- No dedicated commercial marketplace for finance agent skills (with payments or ratings) was identified; registries found are indexes of GitHub repositories.
- "Sovereign AI" positioning in finance was not sourced beyond local-model support in open tools.

---

## 7. Positioning: what is not well served that an open-source local evidence workbench could own

### Takeaway
Verifiable, source-linked research with an audit trail exists only inside institutional cloud platforms, while open-source tools are trading agents with thin provenance; a login-free local workbench that makes deterministic verification and the audit record the product, on top of keyless public data, sits in a gap neither side covers.

### Cited Findings
- Institutional scale and price point: Rogo serves 35,000+ professionals at 250+ institutions after a $160M round; Bloomberg's ASKB reaches Terminal seats only; AlphaSense's SuperAnalyst is in enterprise early access — [SiliconANGLE](https://siliconangle.com/2026/04/29/rogo-raises-160m-speed-financial-analysis-ai-agents/); [AI Weekly](https://aiweekly.co/alerts/bloomberg-opens-askb-agentic-ai-interface-to-all-terminal-users-with-custom); [GlobeNewswire](https://www.globenewswire.com/de/news-release/2026/06/03/3305976/0/en/alphasense-introduces-superanalyst-the-always-on-ai-agent-for-decision-grade-intelligence.html)
- The lower-priced professional option disappeared into a platform: Fintool ($100 a month) was acquired by Microsoft in April 2026 — [kurtsh.com](https://kurtsh.com/2026/04/20/news-microsoft-acquires-fintool-financial-services-agent-innovator/)
- Verifiability is the commercial selling point: Kepler validates each number to filing, page and line item and claims general models alone find the right line item only 38 to 46% of the time — [Business Wire](https://www.businesswire.com/news/home/20260521369696/en/)
- Open-source provenance today stops at tool-level records (LangAlpha's Sources panel, Dexter's scratchpad) — [LangAlpha README](https://raw.githubusercontent.com/ginlix-ai/LangAlpha/HEAD/README.md); [Dexter README](https://cdn.jsdelivr.net/gh/virattt/dexter@main/README.md)
- The largest open projects target trading decisions, not surveillance or verification: TradingAgents (about 122k stars), OpenBB (about 76k, data platform), Dexter (about 25k) — [TradingAgents](https://github.com/TauricResearch/TradingAgents); [OpenBB](https://github.com/OpenBB-finance/OpenBB); [DEV review of Dexter](https://dev.to/andrew-ooo/dexter-review-autonomous-ai-agent-for-financial-research-24k-stars-10mg)
- Regulators are asking for exactly the records these tools lack: prompt and output logs, model-version tracking, reconstructable agent chains and human review — [Debevoise on FINRA](https://www.debevoise.com/insights/publications/2025/12/finras-2026-regulatory-oversight-report-continued); [PwC Legal on ESMA](https://legal.pwc.de/content/services/regcore-client-alert/pwc-legal-client-alert-beyond-the-ai-policy-esmas-2027-common-supervisory-action-and-what-it-means-for-investment-services.pdf)
- Client-document custody is a live concern even for incumbents: coverage of ASKB's upload feature notes it is unclear whether uploads reach third-party model providers — [AI Weekly](https://aiweekly.co/alerts/bloomberg-opens-askb-agentic-ai-interface-to-all-terminal-users-with-custom)
- Enough keyless primary data exists to run the core loop without any vendor account: SEC XBRL and filings, GLEIF, OpenFIGI, filings.xbrl.org, OFAC — [SEC API docs](https://www.sec.gov/edgar/sec-api-documentation); [GLEIF Level 2](https://www.gleif.org/en/lei-data/access-and-use-lei-data/level-2-data-who-owns-whom); [OpenFIGI](https://www.openfigi.com/api/documentation); [filings.xbrl.org](https://filings.xbrl.org/docs/api); [OFAC SLS](https://ofac.treasury.gov/sanctions-list-service)

### Inferences
- Unserved user: independent analysts and funds too small for Rogo, Hebbia, AlphaSense or a Terminal, who still need work that survives a compliance question. Their open-source options today either trade (TradingAgents, Vibe-Trading, LangAlpha) or track holdings (Wealthfolio, Ghostfolio); none assembles a cited report whose every figure is checked against a primary filing.
- Ownable ground: (1) claim-level evidence, where each sentence in a report links to a stored source span and carries a deterministic verification status; (2) surveillance of a held portfolio through free filings feeds, forensic scores, restatement diffs, sanctions and ownership checks, with no account anywhere; (3) a local, append-only audit log that answers FINRA- and ESMA-style questions about model version, prompts, sources and human sign-off; (4) custody, since documents, keys and logs never leave the machine and the model can be local.
- Honest limits to state up front: no licensed broker research, expert calls or real-time prices; Asia-Pacific and Canadian filings need manual import because of site terms; OpenSanctions-grade screening needs the user's own licence when used by a business.
- Naming caution for the planner: product names already active in this space include Kepler, Minsky, Dexter, Max, Felix, Matrix, Mercury, Sure and Fincept.

### Gaps
- No market sizing or user research on independent analysts and small funds was found.
- No evidence was collected on willingness of small funds to run local models versus cloud APIs.
- Whether any closed-source desktop competitor targets this niche was not researched.
