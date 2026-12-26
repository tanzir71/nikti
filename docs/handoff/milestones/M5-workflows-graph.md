# M5 · Workflows and graph

**Outcome.** Recurring work is described in a sentence and runs on a schedule with fixed permissions. Ownership and board links are readable as lanes, and uncertain links wait for a decision.

**Read first.** `01-product.md` (Workflows, Graph), `design/screens/08-workflow-builder.png`, `09-graph.png`. In the source: `runtime/automation.rs` (60-second tick, `scheduled_surveillance`, `watchlist_monitor`), `skill_recipes`, `playbooks/`, `graph/mod.rs`, `runtime/edge_reviews.rs`, `sources/` GLEIF hierarchy, sanctions connectors.

## Tasks

### Workflows

- **M5-T1 Model.** Tables `workflows`, `workflow_versions`, `workflow_steps`, `workflow_runs`, `workflow_run_steps`. A step has a verb, a sentence, typed parameters and a permission derived from the verb. Verbs and permissions are fixed in code:

  | Verb | Does | Permission |
  |---|---|---|
  | When | Trigger | n/a |
  | Read | Load documents, extract claims | Runs alone |
  | Compare | Diff filings or periods | Runs alone |
  | Calculate | Compute from facts | Runs alone |
  | Test | Run checks | Stops when unsure and leaves a note |
  | Draft | Produce or update a report or table | Runs alone |
  | Tell | Post to the Desk and notify | Runs alone |
  | Ask | Put a question to the user | Waits |
  | Call | Prepare a call plan | Needs approval each time (M7) |
  | Fetch | Ask Pilot to retrieve a file | Needs approval each time (M8) |

  There is no verb for trading, paying or sending messages, and the parser refuses such requests with a plain explanation.
- **M5-T2 Triggers.** By hand; on a date or interval; when a file arrives in a watched folder; when a watchlist company files (detected by the morning public-source refresh); when a tracked figure changes. The existing automation tick drives them. Runs happen only while the app is open in this milestone; note in the UI when a run was missed and offer to run it now.
- **M5-T3 Draft from a sentence.** `workflow_draft(text)`: map a typed job to steps. Deterministic templates first (the 13 playbooks and the six most common jobs: results note, disclosure watch, quarterly claim check, covenant test, watchlist sweep, sanctions rescreen); with a model, slot filling into those templates. Every guessed value is marked "Assumed" and listed under "I assumed three things" with a Change button.
- **M5-T4 Builder screen.** Stages Describe, Check, Rehearse, Review in the top bar. Left: the described job, assumptions, a composer for changes. Centre: step cards (icon, sentence with the verb in medium weight, permission line, Assumed tag), connectors, a floating toolbar (Step, If, For each, Wait). Right: Questions for the call, Line, "What steps may do". Steps the user edited by hand are marked as theirs and are never overwritten by a later draft.
- **M5-T5 Rehearse.** Run the workflow against a past period with all outside actions (Call, Fetch, Tell) simulated. Show per-step results and what would have been asked or fetched.
- **M5-T6 Turn on, runs, review.** Turning on creates a version; edits create a new version that takes effect from the next run. Runs list with status per step. A run ends on a review screen: outputs with a source per answer, a list of "no page found" items with the closest pages, and the open questions that became a call plan or an Ask.
- **M5-T7 Start from anywhere.** "Make this a workflow" on a thread, a sweep and a saved Library filter pre-fills the builder from what is on screen.
- **M5-T8 Activity.** A side sheet from the sidebar's Activity row with filters Needs you, Running, Failed, Done, fed by document jobs, imports, sweeps and workflow runs.
- **M5-T8b Run while the app is closed (off by default).** The automation tick only fires while the window is open. Add a headless mode to the same binary (`nikti --run-due`: open the workspace, run due sweeps and workflow steps that need no approval, write to the run and egress logs, exit) and a Settings switch "Run scheduled work when Nikti is closed" that creates or removes one OS scheduler entry (Task Scheduler on Windows, a launchd agent on macOS, a systemd user timer on Linux). Headless runs never approve anything: steps that need a yes wait in Activity. No tray icon and no launch-at-login.

### Graph

- **M5-T9 Lanes view.** `graph_lanes(entity_id, hops)` returning owners, subsidiaries and companies sharing directors, each edge with percentage, source and whether it is model-read. Render three lanes around the company card with orthogonal connectors; solid for register or filing, dashed for model reading. Lanes or Network toggle (Network can reuse a simple force layout; keep it secondary).
- **M5-T10 Edge detail and review.** Clicking an edge or node opens the detail panel with its evidence. The review queue lists model-read edges with accept and reject (existing commands).
- **M5-T11 Sanctions match review.** For a name match against OFAC or UN lists, show a comparison table (name, country, registration year, identifier) and two decisions: "Not the same entity", "Same entity". Decisions are stored in `sanction_match_reviews` and suppress or raise the flag on the watchlist. A third action, "Ask the registrar by phone", creates an open question for Calls.
- **M5-T12 Edges from documents.** With the private adapters gone, relationship edges come from GLEIF, from exhibit lists and related-party notes in the user's filings through the existing model-assisted relationship extraction (always entering the review queue), and from manual entry.

## Milestone checks

1. Type the job from the design ("Whenever a watchlist company files…"): six steps appear with the right verbs and permissions and three assumptions.
2. Rehearse on the sample workspace's previous quarter completes with no outside action taken (assert no egress and no call plan rows created).
3. A request such as "and sell the position if margin falls" is refused with an explanation and no step is created.
4. The graph for a sample company shows owners, subsidiaries and shared directors; rejecting a model-read edge removes it from detectors' input.
5. Tests for verb permissions, trigger evaluation and versioning pass. Compare with the two screens. Push.
