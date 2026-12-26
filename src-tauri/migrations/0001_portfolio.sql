-- Initial portfolio schema. The caller owns the transaction and user_version.

-- Tables

CREATE TABLE app_metadata (
  key TEXT PRIMARY KEY COLLATE BINARY,
  value TEXT NOT NULL
);

CREATE TABLE documents (
  id TEXT PRIMARY KEY COLLATE BINARY,
  source TEXT NOT NULL CHECK (source = 'local'),
  company_id TEXT COLLATE BINARY,
  relative_path TEXT,
  backend_record_id TEXT,
  content_hash TEXT NOT NULL,
  etag TEXT,
  page_count INTEGER,
  indexed_at INTEGER,
  fetched_at INTEGER,
  stale INTEGER NOT NULL DEFAULT 0 CHECK (stale IN (0, 1))
);

CREATE TABLE chunks (
  id INTEGER PRIMARY KEY,
  document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
  ordinal INTEGER NOT NULL,
  text TEXT NOT NULL,
  page INTEGER,
  bbox TEXT,
  section TEXT,
  token_count INTEGER,
  content_hash TEXT NOT NULL, extraction_method TEXT NOT NULL DEFAULT 'text'
  CHECK (extraction_method IN ('text', 'ocr')), ocr_confidence REAL
  CHECK (ocr_confidence IS NULL OR (ocr_confidence >= 0 AND ocr_confidence <= 1)),
  UNIQUE(document_id, ordinal)
);

CREATE VIRTUAL TABLE chunks_fts USING fts5(
  text,
  content='chunks',
  content_rowid='id',
  tokenize='unicode61'
);

CREATE VIRTUAL TABLE IF NOT EXISTS chunks_vec USING vec0(
  chunk_id INTEGER PRIMARY KEY,
  embedding FLOAT[768]
);

CREATE TABLE facts (
  id INTEGER PRIMARY KEY,
  backend_record_id TEXT NOT NULL COLLATE BINARY,
  company_id TEXT NOT NULL COLLATE BINARY,
  metric TEXT NOT NULL COLLATE BINARY,
  period TEXT NOT NULL COLLATE BINARY,
  value TEXT NOT NULL,
  unit TEXT,
  scale INTEGER,
  source_document_id TEXT NOT NULL REFERENCES documents(id),
  source_page INTEGER NOT NULL,
  source_bbox TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,
  adapter_id TEXT NOT NULL,
  adapter_version TEXT NOT NULL, provenance TEXT NOT NULL DEFAULT 'sourced'
  CHECK (provenance IN ('sourced', 'analyst')), analyst_source TEXT,
  UNIQUE(company_id, metric, period)
);

CREATE TABLE entities (
  id TEXT PRIMARY KEY COLLATE BINARY,
  kind TEXT NOT NULL,
  canonical_name TEXT NOT NULL COLLATE BINARY,
  aliases TEXT NOT NULL DEFAULT '[]',
  external_ids TEXT NOT NULL DEFAULT '{}',
  in_portfolio INTEGER NOT NULL DEFAULT 0 CHECK (in_portfolio IN (0, 1))
, origin TEXT NOT NULL DEFAULT 'portfolio');

CREATE TABLE alias_decisions (
  alias TEXT PRIMARY KEY COLLATE BINARY,
  entity_id TEXT NOT NULL REFERENCES entities(id),
  normalized_alias TEXT NOT NULL COLLATE BINARY,
  decided_by TEXT NOT NULL,
  decided_at INTEGER NOT NULL,
  version INTEGER NOT NULL
);

CREATE TABLE edges (
  id INTEGER PRIMARY KEY,
  src TEXT NOT NULL REFERENCES entities(id),
  dst TEXT NOT NULL REFERENCES entities(id),
  kind TEXT NOT NULL COLLATE BINARY,
  period TEXT COLLATE BINARY,
  value TEXT,
  unit TEXT,
  scale INTEGER,
  confidence REAL NOT NULL,
  extraction_method TEXT NOT NULL CHECK (extraction_method IN ('deterministic', 'model_extracted', 'analyst_confirmed')),
  verbatim TEXT,
  backend_record_id TEXT NOT NULL,
  source_document_id TEXT NOT NULL REFERENCES documents(id),
  source_page INTEGER NOT NULL,
  source_bbox TEXT NOT NULL,
  fetched_at INTEGER NOT NULL
, adapter_id TEXT COLLATE BINARY, adapter_version TEXT COLLATE BINARY);

CREATE TABLE adapter_contracts (
  adapter_id TEXT NOT NULL COLLATE BINARY,
  version TEXT NOT NULL COLLATE BINARY,
  contract_hash TEXT NOT NULL,
  last_checked_at INTEGER NOT NULL,
  status TEXT NOT NULL,
  parsed_count INTEGER NOT NULL DEFAULT 0,
  skipped_count INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY(adapter_id, version)
);

CREATE TABLE runs (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT,
  status TEXT NOT NULL,
  scope TEXT NOT NULL,
  fingerprint TEXT NOT NULL,
  coverage TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  completed_at INTEGER,
  partial INTEGER NOT NULL DEFAULT 0 CHECK (partial IN (0, 1))
);

CREATE TABLE run_steps (
  id TEXT PRIMARY KEY COLLATE BINARY,
  run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  ordinal INTEGER NOT NULL,
  kind TEXT NOT NULL,
  status TEXT NOT NULL,
  input TEXT NOT NULL,
  output TEXT,
  started_at INTEGER,
  completed_at INTEGER, progress_current INTEGER NOT NULL DEFAULT 0, progress_total INTEGER, retry_count INTEGER NOT NULL DEFAULT 0, error TEXT,
  UNIQUE(run_id, ordinal)
);

CREATE TABLE dismissals (
  finding_fingerprint TEXT PRIMARY KEY COLLATE BINARY,
  structure_fingerprint TEXT NOT NULL,
  reason TEXT NOT NULL,
  dismissed_by TEXT NOT NULL,
  dismissed_at INTEGER NOT NULL,
  expires_at INTEGER
);

CREATE TABLE threads (
  id TEXT PRIMARY KEY COLLATE BINARY,
  title TEXT NOT NULL,
  kind TEXT NOT NULL,
  manifest TEXT,
  pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
  scope TEXT NOT NULL,
  period TEXT,
  schedule TEXT,
  created_by TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
, archived_at INTEGER);

CREATE TABLE derived_cache (
  cache_key TEXT PRIMARY KEY COLLATE BINARY,
  kind TEXT NOT NULL,
  input_fingerprint TEXT NOT NULL,
  payload TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  last_accessed_at INTEGER NOT NULL,
  app_schema_version INTEGER NOT NULL
);

CREATE TABLE egress_log (
  id TEXT PRIMARY KEY COLLATE BINARY,
  timestamp INTEGER NOT NULL,
  call_site TEXT NOT NULL,
  data_class TEXT NOT NULL,
  provider TEXT NOT NULL,
  served_model TEXT,
  input_tokens INTEGER,
  output_tokens INTEGER
, run_id TEXT REFERENCES runs(id) ON DELETE SET NULL, estimated_cost_usd TEXT, outcome TEXT NOT NULL DEFAULT 'completed'
  CHECK (outcome IN ('started', 'completed', 'failed')), error_code TEXT, prompt_id TEXT, prompt_version INTEGER, input_tokens_estimated INTEGER);

CREATE TABLE run_step_dependencies (
  run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  step_id TEXT NOT NULL REFERENCES run_steps(id) ON DELETE CASCADE,
  depends_on_step_id TEXT NOT NULL REFERENCES run_steps(id) ON DELETE CASCADE,
  PRIMARY KEY (step_id, depends_on_step_id),
  CHECK (step_id <> depends_on_step_id)
);

CREATE TABLE finding_notes (
  id TEXT PRIMARY KEY COLLATE BINARY,
  finding_fingerprint TEXT NOT NULL COLLATE BINARY,
  period TEXT,
  note TEXT NOT NULL,
  author_id TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE "findings" (
  id TEXT NOT NULL COLLATE BINARY,
  run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  fingerprint TEXT NOT NULL COLLATE BINARY,
  detector TEXT NOT NULL,
  severity TEXT NOT NULL,
  lifecycle TEXT NOT NULL,
  payload TEXT NOT NULL,
  input_fingerprint TEXT NOT NULL,
  PRIMARY KEY (run_id, fingerprint)
);

CREATE TABLE thread_blocks (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
  ordinal INTEGER NOT NULL,
  payload TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  UNIQUE(thread_id, ordinal)
);

CREATE TABLE resolution_gaps (
  normalized_alias TEXT PRIMARY KEY COLLATE BINARY,
  alias TEXT NOT NULL,
  source TEXT NOT NULL,
  candidates TEXT NOT NULL DEFAULT '[]',
  first_seen_at INTEGER NOT NULL,
  last_seen_at INTEGER NOT NULL
);

CREATE TABLE view_artifacts (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
  source_block_id TEXT NOT NULL REFERENCES thread_blocks(id) ON DELETE CASCADE,
  payload TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  UNIQUE(thread_id, source_block_id)
);

CREATE TABLE edge_review_decisions (
  review_key TEXT PRIMARY KEY COLLATE BINARY,
  decision TEXT NOT NULL CHECK (decision IN ('confirmed', 'rejected')),
  decided_by TEXT NOT NULL,
  decided_at INTEGER NOT NULL,
  verbatim TEXT NOT NULL
);

CREATE TABLE standard_models (
  id TEXT PRIMARY KEY COLLATE BINARY,
  family TEXT NOT NULL,
  label TEXT NOT NULL,
  value_kind TEXT NOT NULL CHECK(value_kind IN ('money','ratio','count','text','date')),
  unit_required INTEGER NOT NULL CHECK(unit_required IN (0,1)),
  registry_version TEXT NOT NULL
);

CREATE TABLE model_aliases (
  alias TEXT PRIMARY KEY COLLATE BINARY,
  model_id TEXT NOT NULL REFERENCES standard_models(id),
  decided_by TEXT NOT NULL,
  decided_at INTEGER NOT NULL
);

CREATE TABLE sources (
  id TEXT PRIMARY KEY COLLATE BINARY,
  display_name TEXT NOT NULL,
  authority TEXT NOT NULL CHECK(authority IN ('primary','secondary','derived','analyst')),
  last_as_of INTEGER,
  last_success_at INTEGER,
  last_error TEXT
);

CREATE TABLE source_coverage (
  source_id TEXT NOT NULL REFERENCES sources(id),
  model_id TEXT NOT NULL REFERENCES standard_models(id),
  entity_id TEXT REFERENCES entities(id),
  observed_at INTEGER NOT NULL,
  claim_count INTEGER NOT NULL DEFAULT 0 CHECK(claim_count >= 0)
);

CREATE TABLE fact_claims (
  id TEXT PRIMARY KEY COLLATE BINARY,
  entity_id TEXT NOT NULL REFERENCES entities(id),
  model_id TEXT NOT NULL REFERENCES standard_models(id),
  period TEXT NOT NULL COLLATE BINARY,
  basis TEXT NOT NULL DEFAULT 'consolidated' CHECK(basis IN ('consolidated','standalone','segment')),
  currency TEXT NOT NULL,
  restatement_index INTEGER NOT NULL DEFAULT 0 CHECK(restatement_index >= 0),
  value TEXT NOT NULL,
  unit TEXT,
  scale INTEGER,
  source_id TEXT NOT NULL REFERENCES sources(id),
  authority TEXT NOT NULL CHECK(authority IN ('primary','secondary','derived','analyst')),
  provenance TEXT NOT NULL CHECK(provenance IN ('sourced','analyst','composed','derived')),
  backend_record_id TEXT NOT NULL,
  source_document_id TEXT NOT NULL REFERENCES documents(id),
  source_page INTEGER NOT NULL,
  source_bbox TEXT NOT NULL,
  adapter_id TEXT NOT NULL,
  adapter_version TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,
  record_as_of INTEGER NOT NULL,
  extra_json TEXT NOT NULL DEFAULT '{}',
  active INTEGER NOT NULL DEFAULT 1 CHECK(active IN (0,1)),
  UNIQUE(entity_id, model_id, period, basis, currency, restatement_index, source_id, backend_record_id)
);

CREATE TABLE fact_claim_versions (
  claim_id TEXT NOT NULL,
  content_hash TEXT NOT NULL,
  payload TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,
  PRIMARY KEY(claim_id, content_hash)
);

CREATE TABLE fact_claims_unmapped (
  id TEXT PRIMARY KEY COLLATE BINARY,
  legacy_metric TEXT NOT NULL,
  payload TEXT NOT NULL,
  reason TEXT NOT NULL,
  migrated_at INTEGER NOT NULL
);

CREATE TABLE resolved_facts (
  entity_id TEXT NOT NULL REFERENCES entities(id),
  model_id TEXT NOT NULL REFERENCES standard_models(id),
  period TEXT NOT NULL COLLATE BINARY,
  basis TEXT NOT NULL,
  currency TEXT NOT NULL,
  value TEXT,
  unit TEXT,
  scale INTEGER,
  method TEXT NOT NULL CHECK(method IN ('single_source','agreement','authority_rule','analyst_decision','unresolved')),
  selected_claim_id TEXT REFERENCES fact_claims(id),
  decided_by TEXT,
  decided_at INTEGER,
  resolved_at INTEGER NOT NULL,
  input_fingerprint TEXT NOT NULL DEFAULT '',
  CHECK((method = 'unresolved' AND value IS NULL AND selected_claim_id IS NULL) OR (method <> 'unresolved' AND value IS NOT NULL AND selected_claim_id IS NOT NULL)),
  PRIMARY KEY(entity_id, model_id, period, basis, currency)
);

CREATE TABLE check_runs (
 id TEXT PRIMARY KEY COLLATE BINARY, run_id TEXT REFERENCES runs(id) ON DELETE CASCADE,
 suite_id TEXT NOT NULL, suite_version INTEGER NOT NULL, suite_payload TEXT NOT NULL,
 scope TEXT NOT NULL, started_at INTEGER NOT NULL, completed_at INTEGER,
 status TEXT NOT NULL CHECK(status IN ('running','completed','failed')),
 input_fingerprint TEXT NOT NULL, snapshot TEXT NOT NULL, outcome TEXT
);

CREATE TABLE check_results (
 id TEXT PRIMARY KEY COLLATE BINARY, check_run_id TEXT NOT NULL REFERENCES check_runs(id) ON DELETE CASCADE,
 ordinal INTEGER NOT NULL, check_id TEXT NOT NULL COLLATE BINARY, check_version TEXT NOT NULL,
 family TEXT NOT NULL CHECK(family IN ('claim_vs_source','internal_consistency','cross_source','freshness')),
 subject TEXT NOT NULL, verdict TEXT NOT NULL CHECK(verdict IN ('confirmed','contradicted','unsupported','not_checked')),
 expected TEXT, observed TEXT, delta TEXT, tolerance TEXT, not_checked_reason TEXT, severity TEXT,
 citations TEXT NOT NULL DEFAULT '[]', duration_ms INTEGER NOT NULL, route TEXT NOT NULL, payload TEXT NOT NULL,
 CHECK((verdict='not_checked' AND not_checked_reason IS NOT NULL AND length(trim(not_checked_reason))>0)
    OR (verdict<>'not_checked' AND not_checked_reason IS NULL)),
 CHECK(severity IS NULL OR verdict='contradicted'),
 UNIQUE(check_run_id,ordinal)
);

CREATE TABLE document_claims (
 id TEXT PRIMARY KEY COLLATE BINARY, document_id TEXT NOT NULL REFERENCES documents(id),
 payload TEXT NOT NULL, input_fingerprint TEXT NOT NULL, extractor_model TEXT NOT NULL,
 extracted_at INTEGER NOT NULL
);

CREATE TABLE disagreements (
 id TEXT PRIMARY KEY COLLATE BINARY, entity_id TEXT NOT NULL REFERENCES entities(id),
 model_id TEXT NOT NULL REFERENCES standard_models(id), period TEXT NOT NULL, basis TEXT NOT NULL,currency TEXT NOT NULL,
 claim_ids TEXT NOT NULL, spread TEXT, reason TEXT NOT NULL,
 status TEXT NOT NULL DEFAULT 'open' CHECK(status IN ('open','resolved','accepted')),
 resolved_claim_id TEXT REFERENCES fact_claims(id), decision_reason TEXT, decided_by TEXT, decided_at INTEGER,
 first_seen_at INTEGER NOT NULL, input_fingerprint TEXT NOT NULL, payload TEXT NOT NULL,
 CHECK(status='open' OR (decision_reason IS NOT NULL AND length(trim(decision_reason))>0 AND decided_by IS NOT NULL AND decided_at IS NOT NULL))
);

CREATE TABLE resolution_decisions (
 id TEXT PRIMARY KEY COLLATE BINARY, disagreement_id TEXT NOT NULL REFERENCES disagreements(id),
 selected_claim_id TEXT REFERENCES fact_claims(id), input_fingerprint TEXT NOT NULL,
 reason TEXT NOT NULL CHECK(length(trim(reason))>0), decided_by TEXT NOT NULL, decided_at INTEGER NOT NULL,
 action TEXT NOT NULL CHECK(action IN ('select','accept'))
);

CREATE TABLE check_suites (
 id TEXT PRIMARY KEY COLLATE BINARY,version INTEGER NOT NULL,payload TEXT NOT NULL,
 builtin INTEGER NOT NULL DEFAULT 0 CHECK(builtin IN(0,1)),created_at INTEGER NOT NULL,updated_at INTEGER NOT NULL
);

CREATE TABLE research_answers (
 id TEXT PRIMARY KEY COLLATE BINARY,thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
 block_id TEXT REFERENCES thread_blocks(id) ON DELETE CASCADE,payload TEXT NOT NULL,fingerprint TEXT NOT NULL,created_at INTEGER NOT NULL
);

CREATE TABLE currency_reviews (
  id TEXT PRIMARY KEY,
  pair_key TEXT NOT NULL,
  input_fingerprint TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  model_id TEXT NOT NULL,
  active INTEGER NOT NULL DEFAULT 1 CHECK(active IN (0,1)),
  payload TEXT NOT NULL,
  UNIQUE(pair_key,input_fingerprint)
);

CREATE TABLE currency_review_decisions (
  id TEXT PRIMARY KEY,
  comparison_id TEXT NOT NULL REFERENCES currency_reviews(id),
  input_fingerprint TEXT NOT NULL,
  selected_claim_id TEXT,
  reason TEXT NOT NULL,
  decided_by TEXT NOT NULL,
  decided_at INTEGER NOT NULL
);

CREATE TABLE analyst_datasets (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
  scope TEXT NOT NULL COLLATE BINARY,
  document_id TEXT NOT NULL UNIQUE REFERENCES documents(id),
  file_name TEXT NOT NULL,
  source_bytes BLOB NOT NULL CHECK (length(source_bytes) BETWEEN 1 AND 131072),
  content_hash TEXT NOT NULL,
  imported_by TEXT NOT NULL CHECK (length(trim(imported_by)) > 0),
  imported_at INTEGER NOT NULL,
  UNIQUE(thread_id, content_hash)
);

CREATE TABLE thread_documents (
  thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
  document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
  attached_at INTEGER NOT NULL,
  PRIMARY KEY (thread_id, document_id)
);

CREATE TABLE thread_messages (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
  ordinal INTEGER NOT NULL,
  role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
  content TEXT NOT NULL,
  created_at INTEGER NOT NULL, via_follow_up INTEGER NOT NULL DEFAULT 0
  CHECK (via_follow_up IN (0, 1)), display_content TEXT,
  UNIQUE(thread_id, ordinal)
);

CREATE TABLE conversation_turns (
  user_message_id TEXT PRIMARY KEY COLLATE BINARY REFERENCES thread_messages(id) ON DELETE CASCADE,
  thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
  assistant_message_id TEXT UNIQUE COLLATE BINARY REFERENCES thread_messages(id) ON DELETE SET NULL,
  deep_research INTEGER NOT NULL DEFAULT 0 CHECK (deep_research IN (0, 1)),
  state TEXT NOT NULL CHECK (state IN ('pending', 'completed', 'failed')),
  source_count INTEGER NOT NULL DEFAULT 0,
  freshness TEXT NOT NULL DEFAULT '[]',
  error_message TEXT,
  started_at INTEGER NOT NULL,
  completed_at INTEGER
, context_trace TEXT CHECK(context_trace IS NULL OR json_valid(context_trace)));

CREATE TABLE thread_message_grounding (
  message_id TEXT PRIMARY KEY COLLATE BINARY REFERENCES thread_messages(id) ON DELETE CASCADE,
  grounding TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE automations (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('scheduled_surveillance', 'watchlist_monitor')),
  cadence_seconds INTEGER NOT NULL CHECK (cadence_seconds >= 60),
  config TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT '{}',
  enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
  last_run_at INTEGER,
  next_run_at INTEGER NOT NULL,
  last_error TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE(thread_id, kind)
);

CREATE TABLE automation_events (
  id TEXT PRIMARY KEY COLLATE BINARY,
  automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
  fingerprint TEXT NOT NULL COLLATE BINARY,
  kind TEXT NOT NULL,
  payload TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  notified_at INTEGER,
  UNIQUE(automation_id, fingerprint)
);

CREATE TABLE skill_recipes (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  steps TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE opendata_snapshots (
  sha256 TEXT PRIMARY KEY COLLATE BINARY,
  connector_id TEXT NOT NULL,
  url TEXT NOT NULL,
  status INTEGER,
  content_type TEXT NOT NULL,
  byte_len INTEGER NOT NULL CHECK(byte_len >= 0),
  payload BLOB NOT NULL,
  retrieved_at INTEGER NOT NULL
, origin TEXT NOT NULL DEFAULT 'network'
  CHECK(origin IN ('network','user_import','bundled_seed')));

CREATE TABLE opendata_records (
  id TEXT PRIMARY KEY COLLATE BINARY, connector_id TEXT NOT NULL, kind TEXT NOT NULL,
  entity_id TEXT, subject TEXT NOT NULL, metric TEXT NOT NULL, period TEXT NOT NULL,
  value TEXT NOT NULL, unit TEXT, provenance_json TEXT NOT NULL,
  snapshot_sha256 TEXT NOT NULL REFERENCES opendata_snapshots(sha256), created_at INTEGER NOT NULL
);

CREATE TABLE entity_identifiers (
  entity_id TEXT NOT NULL, scheme TEXT NOT NULL CHECK(scheme IN ('lei','wikidata','cik','isin','tadawul','cr')),
  value TEXT NOT NULL, source TEXT NOT NULL, confidence TEXT NOT NULL,
  reviewed INTEGER NOT NULL DEFAULT 0 CHECK(reviewed IN (0,1)), created_at INTEGER NOT NULL,
  PRIMARY KEY(entity_id, scheme, value)
);

CREATE TABLE source_preferences (
  connector_id TEXT PRIMARY KEY, enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)), updated_at INTEGER NOT NULL
);

CREATE TABLE open_data_settings (
  key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER NOT NULL
);

CREATE TABLE thread_message_fetch_reports (
  message_id TEXT PRIMARY KEY, report_json TEXT NOT NULL, created_at INTEGER NOT NULL
);

CREATE TABLE thread_message_response (
  message_id TEXT PRIMARY KEY REFERENCES thread_messages(id) ON DELETE CASCADE,
  mode TEXT NOT NULL CHECK(mode IN ('discovery','general','research','clarification')),
  discovery TEXT CHECK(discovery IS NULL OR discovery IN ('companies','sources','capabilities'))
);

CREATE TABLE follow_ups (
  id TEXT NOT NULL,
  anchor_kind TEXT NOT NULL,
  anchor_id TEXT NOT NULL,
  thread_id TEXT,
  ordinal INTEGER NOT NULL,
  payload TEXT NOT NULL,
  data_epoch INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (anchor_kind, anchor_id, id, data_epoch)
);

CREATE TABLE follow_up_events (
  id TEXT PRIMARY KEY,
  follow_up_id TEXT NOT NULL,
  thread_id TEXT,
  event TEXT NOT NULL,
  at TEXT NOT NULL
);

CREATE TABLE data_epoch (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  value INTEGER NOT NULL
);

CREATE TABLE document_jobs (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT NOT NULL COLLATE BINARY,
  template TEXT NOT NULL,
  depth TEXT NOT NULL,
  scope TEXT NOT NULL,
  options TEXT NOT NULL,
  plan TEXT,
  state TEXT NOT NULL CHECK (state IN ('planned','running','delivered','enriching','completed','failed','cancelled')),
  phase TEXT,
  artifact_v1 TEXT,
  artifact_v2 TEXT,
  created_at INTEGER NOT NULL,
  finished_at INTEGER
, formats TEXT NOT NULL DEFAULT '[]', improve_wording INTEGER NOT NULL DEFAULT 0, target_node_id TEXT);

CREATE TABLE document_job_steps (
  job_id TEXT NOT NULL COLLATE BINARY,
  node_id TEXT NOT NULL COLLATE BINARY,
  kind TEXT NOT NULL CHECK (kind IN ('plan','produce','interpret','realise','synthesise','assemble','qa','render','enrich')),
  fingerprint TEXT NOT NULL COLLATE BINARY,
  state TEXT NOT NULL CHECK (state IN ('pending','running','completed','failed','cancelled')),
  attempts INTEGER NOT NULL DEFAULT 0,
  output TEXT,
  error TEXT,
  started_at INTEGER,
  finished_at INTEGER,
  PRIMARY KEY (job_id, node_id, kind)
);

CREATE TABLE review_thresholds (
  key TEXT PRIMARY KEY COLLATE BINARY,
  value TEXT NOT NULL,
  unit TEXT NOT NULL,
  description TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE universe_companies (
  id TEXT PRIMARY KEY COLLATE BINARY,
  symbol TEXT,
  name_en TEXT NOT NULL,
  name_ar TEXT,
  sector TEXT,
  wikidata_qid TEXT,
  wiki_en TEXT,
  wiki_ar TEXT,
  news_query TEXT
);

CREATE TABLE trend_signals (
  universe_id TEXT NOT NULL COLLATE BINARY,
  signal TEXT NOT NULL COLLATE BINARY,
  window_end INTEGER NOT NULL,
  value TEXT NOT NULL,
  baseline TEXT NOT NULL,
  ratio TEXT NOT NULL,
  snapshot_sha256 TEXT NOT NULL COLLATE BINARY,
  source TEXT NOT NULL,
  detail TEXT,
  PRIMARY KEY (universe_id, signal, window_end, snapshot_sha256)
);

CREATE TABLE interest_events (
  id TEXT PRIMARY KEY COLLATE BINARY,
  entity_id TEXT NOT NULL COLLATE BINARY,
  kind TEXT NOT NULL COLLATE BINARY,
  weight TEXT NOT NULL,
  thread_id TEXT,
  at INTEGER NOT NULL
);

CREATE TABLE idea_events (
  id TEXT PRIMARY KEY COLLATE BINARY,
  idea_id TEXT NOT NULL COLLATE BINARY,
  entity_id TEXT,
  event TEXT NOT NULL COLLATE BINARY,
  at INTEGER NOT NULL
);

CREATE TABLE idea_preferences (
  key TEXT PRIMARY KEY COLLATE BINARY,
  value TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE start_model_cache (
  cache_key TEXT PRIMARY KEY COLLATE BINARY,
  data_epoch INTEGER NOT NULL,
  payload TEXT NOT NULL,
  computed_at INTEGER NOT NULL
);

CREATE TABLE pasted_tables (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT NOT NULL COLLATE BINARY,
  document_id TEXT NOT NULL COLLATE BINARY,
  entity_id TEXT,
  raw_sha256 TEXT NOT NULL COLLATE BINARY,
  rows INTEGER NOT NULL,
  columns INTEGER NOT NULL,
  shape TEXT NOT NULL,
  mapping TEXT,
  created_at INTEGER NOT NULL,
  UNIQUE(thread_id, raw_sha256)
);

CREATE TABLE pasted_cells (
  table_id TEXT NOT NULL COLLATE BINARY,
  row_index INTEGER NOT NULL,
  column_index INTEGER NOT NULL,
  locator TEXT NOT NULL COLLATE BINARY,
  value TEXT NOT NULL,
  PRIMARY KEY(table_id, row_index, column_index)
);

CREATE TABLE "artifacts" (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT NOT NULL COLLATE BINARY,
  message_id TEXT REFERENCES thread_messages(id) ON DELETE SET NULL,
  skill_id TEXT NOT NULL COLLATE BINARY,
  kind TEXT NOT NULL,
  title TEXT NOT NULL,
  relative_path TEXT NOT NULL,
  byte_len INTEGER NOT NULL,
  thumbnail BLOB,
  dataset TEXT NOT NULL,
  plan TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  parent_artifact_id TEXT,
  document_family_id TEXT COLLATE BINARY,
  document_fingerprint TEXT COLLATE BINARY,
  document_template TEXT COLLATE BINARY,
  document_version INTEGER NOT NULL DEFAULT 1,
  archived_at INTEGER
);

CREATE TABLE trend_refresh_state (
  id INTEGER PRIMARY KEY CHECK(id = 1),
  window_end INTEGER NOT NULL,
  sequence_sha256 TEXT NOT NULL COLLATE BINARY,
  next_index INTEGER NOT NULL CHECK(next_index >= 0),
  request_count INTEGER NOT NULL CHECK(request_count >= 0),
  state TEXT NOT NULL CHECK(state IN ('running','paused','complete')),
  last_error TEXT,
  updated_at INTEGER NOT NULL
);

CREATE TABLE trend_articles (
  universe_id TEXT NOT NULL COLLATE BINARY,
  window_end INTEGER NOT NULL,
  rank INTEGER NOT NULL CHECK(rank BETWEEN 1 AND 10),
  url TEXT NOT NULL COLLATE BINARY,
  title TEXT NOT NULL,
  domain TEXT,
  source_country TEXT,
  published_at INTEGER,
  snapshot_sha256 TEXT NOT NULL COLLATE BINARY,
  retrieved_at INTEGER NOT NULL,
  PRIMARY KEY (universe_id, snapshot_sha256, rank)
);

CREATE TABLE interest_topic_events (
  id TEXT PRIMARY KEY COLLATE BINARY,
  topic TEXT NOT NULL COLLATE BINARY,
  kind TEXT NOT NULL COLLATE BINARY,
  weight TEXT NOT NULL,
  thread_id TEXT,
  at INTEGER NOT NULL
);

CREATE TABLE idea_screen_observations (
  id TEXT PRIMARY KEY COLLATE BINARY,
  entity_id TEXT NOT NULL COLLATE BINARY,
  detector TEXT NOT NULL COLLATE BINARY,
  state TEXT NOT NULL CHECK(state IN ('flagged','clear','not_run')),
  severity TEXT NOT NULL CHECK(severity IN ('high','medium','low')),
  headline TEXT NOT NULL,
  topic TEXT NOT NULL,
  source_at INTEGER NOT NULL,
  input_fingerprint TEXT NOT NULL COLLATE BINARY,
  detail TEXT NOT NULL,
  observed_at INTEGER NOT NULL
);

CREATE TABLE universe_company_aliases (
  namespace TEXT NOT NULL COLLATE BINARY,
  value TEXT NOT NULL COLLATE BINARY,
  universe_id TEXT NOT NULL COLLATE BINARY,
  observed_at INTEGER NOT NULL,
  PRIMARY KEY(namespace, value)
);

CREATE TABLE pack_sources (
  id TEXT PRIMARY KEY COLLATE BINARY,
  manifest_version TEXT NOT NULL,
  tier TEXT NOT NULL CHECK(tier IN ('A','B','C')),
  status TEXT NOT NULL CHECK(status IN ('ready','stale','syncing','unreachable','blocked','drifted','disabled')),
  last_attempt_at INTEGER,
  last_success_at INTEGER,
  publisher_as_of TEXT,
  message TEXT
);

CREATE TABLE pack_series (
  series_id TEXT PRIMARY KEY COLLATE BINARY,
  source_id TEXT NOT NULL REFERENCES pack_sources(id),
  label_en TEXT NOT NULL,
  label_ar TEXT,
  freq TEXT NOT NULL CHECK(freq IN ('A','H','Q','M','W','D')),
  value_kind TEXT NOT NULL CHECK(value_kind IN ('index','percent','fraction','amount','count','ratio')),
  unit TEXT,
  scale INTEGER NOT NULL DEFAULT 0,
  base_period TEXT,
  display_precision INTEGER NOT NULL,
  publisher TEXT NOT NULL,
  publisher_ar TEXT,
  aggregator TEXT,
  publisher_link TEXT,
  facets_json TEXT NOT NULL DEFAULT '{}',
  notes_json TEXT NOT NULL DEFAULT '[]',
  cadence TEXT NOT NULL,
  grace TEXT NOT NULL,
  first_period TEXT,
  last_period TEXT
);

CREATE TABLE pack_observations (
  series_id TEXT NOT NULL REFERENCES pack_series(series_id),
  period TEXT NOT NULL,
  value TEXT NOT NULL,
  snapshot_sha256 TEXT NOT NULL REFERENCES opendata_snapshots(sha256),
  locator TEXT NOT NULL,
  first_seen_at INTEGER NOT NULL,
  PRIMARY KEY(series_id, period, snapshot_sha256)
);

CREATE TABLE pack_revisions (
  series_id TEXT NOT NULL,
  period TEXT NOT NULL,
  old_value TEXT NOT NULL,
  new_value TEXT NOT NULL,
  old_snapshot TEXT NOT NULL,
  new_snapshot TEXT NOT NULL,
  detected_at INTEGER NOT NULL,
  PRIMARY KEY(series_id, period, old_snapshot, new_snapshot)
);

CREATE TABLE pack_derived (
  series_id TEXT NOT NULL,
  period TEXT NOT NULL,
  kind TEXT NOT NULL,
  value TEXT NOT NULL,
  formula TEXT NOT NULL,
  inputs_json TEXT NOT NULL,
  epoch INTEGER NOT NULL,
  PRIMARY KEY(series_id, period, kind, epoch)
);

CREATE TABLE pack_reconciliations (
  concept_id TEXT NOT NULL,
  period TEXT NOT NULL,
  series_a TEXT NOT NULL,
  value_a TEXT NOT NULL,
  series_b TEXT NOT NULL,
  value_b TEXT NOT NULL,
  verdict TEXT NOT NULL CHECK(verdict IN ('match','within_tolerance','mismatch')),
  tolerance TEXT NOT NULL,
  checked_at INTEGER NOT NULL,
  PRIMARY KEY(concept_id, period, series_a, series_b, checked_at)
);

CREATE TABLE pack_readiness (
  concept_id TEXT NOT NULL,
  facet_key TEXT NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('ready','partial','stale','missing')),
  best_series_id TEXT,
  last_period TEXT,
  n_periods INTEGER NOT NULL DEFAULT 0,
  epoch INTEGER NOT NULL,
  PRIMARY KEY(concept_id, facet_key)
);

CREATE TABLE registry_entries (
  registry_id TEXT NOT NULL,
  entry_key TEXT NOT NULL,
  name_en TEXT,
  name_ar TEXT,
  category TEXT,
  licence_no TEXT,
  status TEXT,
  raw_json TEXT NOT NULL,
  snapshot_sha256 TEXT NOT NULL REFERENCES opendata_snapshots(sha256),
  retrieved_at INTEGER NOT NULL,
  PRIMARY KEY(registry_id, entry_key, snapshot_sha256)
);

CREATE TABLE library_meta (
  document_id TEXT PRIMARY KEY,
  pack_id TEXT NOT NULL,
  doc_type TEXT NOT NULL,
  issuer TEXT NOT NULL,
  period TEXT,
  language TEXT NOT NULL,
  url TEXT NOT NULL,
  canonical_url TEXT,
  sha256 TEXT NOT NULL,
  version_date TEXT,
  supersedes TEXT
);

CREATE TABLE library_anchors (
  document_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  label TEXT NOT NULL,
  page INTEGER NOT NULL,
  bbox TEXT,
  ord INTEGER NOT NULL,
  PRIMARY KEY(document_id, kind, ord)
);

CREATE TABLE library_passages (
  id INTEGER PRIMARY KEY,
  document_id TEXT NOT NULL REFERENCES library_meta(document_id),
  ordinal INTEGER NOT NULL,
  text TEXT NOT NULL,
  page INTEGER NOT NULL,
  bbox TEXT,
  anchor_kind TEXT,
  anchor_label TEXT,
  snapshot_sha256 TEXT NOT NULL REFERENCES opendata_snapshots(sha256),
  UNIQUE(document_id, ordinal)
);

CREATE VIRTUAL TABLE library_passages_fts USING fts5(
  text, content='library_passages', content_rowid='id', tokenize='unicode61'
);

CREATE TABLE catalogue_sources (
  id TEXT PRIMARY KEY COLLATE BINARY,
  status TEXT NOT NULL CHECK(status IN ('idle','syncing','ready','partial','blocked','unreachable','failed')),
  last_attempt_at TEXT,
  last_success_at TEXT,
  records INTEGER,
  message TEXT,
  checkpoint TEXT
);

CREATE TABLE dataset_catalogue (
  dataset_id TEXT PRIMARY KEY COLLATE BINARY,
  source_id TEXT NOT NULL REFERENCES catalogue_sources(id),
  native_id TEXT NOT NULL,
  publisher_id TEXT,
  publisher_name_en TEXT,
  publisher_name_ar TEXT,
  title_en TEXT,
  title_ar TEXT,
  description_en TEXT,
  description_ar TEXT,
  categories_json TEXT NOT NULL DEFAULT '[]',
  tags_json TEXT NOT NULL DEFAULT '[]',
  frequency TEXT NOT NULL DEFAULT 'unknown'
    CHECK(frequency IN ('daily','weekly','monthly','quarterly','yearly','irregular','one_off','unknown')),
  time_coverage TEXT,
  updated_at TEXT,
  resources_json TEXT NOT NULL DEFAULT '[]',
  licence TEXT,
  licence_class TEXT NOT NULL DEFAULT 'unknown'
    CHECK(licence_class IN ('open','attribution','non_commercial','no_derivatives','restricted','unknown')),
  access TEXT NOT NULL
    CHECK(access IN ('api','file','page','import_only','paid')),
  level TEXT NOT NULL DEFAULT 'L1' CHECK(level IN ('L1','L2','L3')),
  first_seen_at TEXT NOT NULL,
  last_seen_at TEXT NOT NULL,
  removed_at TEXT,
  UNIQUE(source_id, native_id)
);

CREATE VIRTUAL TABLE dataset_catalogue_fts USING fts5(
  dataset_id UNINDEXED,
  title_en,
  title_ar,
  description_en,
  description_ar,
  publisher_name_en,
  publisher_name_ar,
  categories,
  tags,
  tokenize='unicode61 remove_diacritics 2'
);

CREATE VIRTUAL TABLE IF NOT EXISTS dataset_catalogue_vec USING vec0(
  dataset_rowid INTEGER PRIMARY KEY,
  embedding FLOAT[768]
);

CREATE TABLE catalogue_snapshots (
  source_id TEXT NOT NULL REFERENCES catalogue_sources(id),
  page_key TEXT NOT NULL,
  snapshot_sha256 TEXT NOT NULL REFERENCES opendata_snapshots(sha256),
  fetched_at TEXT NOT NULL,
  PRIMARY KEY(source_id, page_key, snapshot_sha256)
);

CREATE TABLE dataset_tables (
  table_id TEXT PRIMARY KEY COLLATE BINARY,
  dataset_id TEXT NOT NULL REFERENCES dataset_catalogue(dataset_id),
  resource_id TEXT NOT NULL,
  sheet TEXT,
  shape TEXT NOT NULL CHECK(shape IN ('long','wide_by_period','wide_by_measure','unstructured')),
  n_rows INTEGER NOT NULL,
  n_cols INTEGER NOT NULL,
  period_range TEXT,
  header_json TEXT NOT NULL,
  profile_json TEXT NOT NULL,
  snapshot_sha256 TEXT NOT NULL REFERENCES opendata_snapshots(sha256),
  created_at TEXT NOT NULL
);

CREATE TABLE dataset_rows (
  table_id TEXT NOT NULL REFERENCES dataset_tables(table_id),
  row_number INTEGER NOT NULL,
  cells_json TEXT NOT NULL,
  PRIMARY KEY(table_id, row_number)
);

CREATE TABLE dataset_links (
  a TEXT NOT NULL REFERENCES dataset_catalogue(dataset_id),
  b TEXT NOT NULL REFERENCES dataset_catalogue(dataset_id),
  kind TEXT NOT NULL CHECK(kind IN ('candidate','same_as','derived_from','subset_of')),
  evidence TEXT NOT NULL CHECK(evidence IN ('metadata','values','review')),
  confidence TEXT NOT NULL,
  reviewed INTEGER NOT NULL DEFAULT 0 CHECK(reviewed IN (0,1)),
  detail TEXT,
  updated_at TEXT NOT NULL,
  PRIMARY KEY(a,b),
  CHECK(a < b)
);

CREATE TABLE promotion_queue (
  dataset_id TEXT PRIMARY KEY REFERENCES dataset_catalogue(dataset_id),
  reason TEXT NOT NULL,
  uses INTEGER NOT NULL DEFAULT 0,
  first_used_at TEXT NOT NULL,
  last_used_at TEXT NOT NULL,
  note TEXT
);

CREATE TABLE pinned_datasets (
  dataset_id TEXT PRIMARY KEY REFERENCES dataset_catalogue(dataset_id),
  pinned_at TEXT NOT NULL,
  last_refresh_at TEXT,
  last_error TEXT
);

CREATE TABLE host_reachability (
  host TEXT PRIMARY KEY COLLATE NOCASE,
  state TEXT NOT NULL CHECK(state IN (
    'reachable','geo_fenced','challenge','waf_403','robots_blocked',
    'rate_limited','dns_fail','tls_fail','unknown'
  )),
  evidence TEXT NOT NULL,
  first_seen_at TEXT NOT NULL,
  last_checked_at TEXT NOT NULL,
  network_hint TEXT,
  consecutive_timeouts INTEGER NOT NULL DEFAULT 0,
  last_timeout_launch TEXT
);

CREATE TABLE thread_state_versions (
  thread_id TEXT NOT NULL REFERENCES threads(id),
  version INTEGER NOT NULL CHECK(version > 0),
  state_json TEXT NOT NULL CHECK(json_valid(state_json)),
  created_at INTEGER NOT NULL,
  PRIMARY KEY(thread_id, version)
);

CREATE TABLE thread_message_resolution (
  message_id TEXT PRIMARY KEY REFERENCES thread_messages(id),
  resolution_json TEXT NOT NULL CHECK(json_valid(resolution_json)),
  created_at INTEGER NOT NULL
);

CREATE TABLE thread_message_context_trace (
  message_id TEXT PRIMARY KEY REFERENCES thread_messages(id),
  trace_json TEXT NOT NULL CHECK(json_valid(trace_json)),
  created_at INTEGER NOT NULL
);

CREATE TABLE government_publishers (
 id TEXT PRIMARY KEY, name_en TEXT NOT NULL, name_ar TEXT NOT NULL,
 kind TEXT NOT NULL, parent_id TEXT, hosts_json TEXT NOT NULL, topics_json TEXT NOT NULL,
 routes_json TEXT NOT NULL, evidence_url TEXT NOT NULL, verified_at TEXT NOT NULL,
 state TEXT NOT NULL DEFAULT 'unexamined', last_attempt_at TEXT, last_success_at TEXT,
 next_refresh_at TEXT, message TEXT, paused INTEGER NOT NULL DEFAULT 0,
 generation INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE government_discovery_queue (
 publisher_id TEXT NOT NULL REFERENCES government_publishers(id), url TEXT NOT NULL,
 generation INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'pending',
 attempts INTEGER NOT NULL DEFAULT 0, checked_at TEXT, message TEXT, priority INTEGER NOT NULL DEFAULT 1,
 PRIMARY KEY(publisher_id,url,generation)
);

CREATE TABLE government_publisher_findings (
 publisher_id TEXT NOT NULL REFERENCES government_publishers(id), code TEXT NOT NULL,
 message TEXT NOT NULL, evidence_url TEXT NOT NULL, recorded_at TEXT NOT NULL,
 PRIMARY KEY(publisher_id,code)
);

CREATE TABLE government_discovery_order (
 publisher_id TEXT NOT NULL, url TEXT NOT NULL, generation INTEGER NOT NULL,
 release_year INTEGER NOT NULL DEFAULT 0, page_number INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY(publisher_id,url,generation),
 FOREIGN KEY(publisher_id,url,generation) REFERENCES government_discovery_queue(publisher_id,url,generation)
);

CREATE TABLE government_discovery_attempts (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 publisher_id TEXT NOT NULL, url TEXT NOT NULL, generation INTEGER NOT NULL,
 started_at TEXT NOT NULL, finished_at TEXT, outcome TEXT NOT NULL DEFAULT 'running', message TEXT
);

CREATE TABLE government_resource_hosts (
 publisher_id TEXT NOT NULL, host TEXT NOT NULL, evidence_url TEXT NOT NULL,
 PRIMARY KEY(publisher_id,host)
);

CREATE TABLE government_publications (
 id TEXT PRIMARY KEY, publisher_id TEXT NOT NULL, title TEXT NOT NULL, language TEXT NOT NULL,
 kind TEXT NOT NULL, url TEXT NOT NULL, listing_url TEXT NOT NULL, format TEXT NOT NULL,
 topics_json TEXT NOT NULL, period TEXT, version_date TEXT,
 first_seen_at TEXT NOT NULL, last_seen_at TEXT NOT NULL, generation INTEGER NOT NULL,
 removed_at TEXT, document_id TEXT, last_attempt_at TEXT, error TEXT
);

CREATE TABLE bundled_data_imports (
 version TEXT PRIMARY KEY, manifest_sha256 TEXT NOT NULL, imported_at TEXT NOT NULL
);

CREATE TABLE government_inventory_snapshots (
 id TEXT PRIMARY KEY, source_url TEXT NOT NULL, captured_at TEXT NOT NULL,
 expected_entities INTEGER, captured_entities INTEGER NOT NULL, complete INTEGER NOT NULL,
 evidence TEXT NOT NULL
);

CREATE TABLE government_directory_entities (
 directory_url TEXT PRIMARY KEY, title TEXT NOT NULL, publisher_id TEXT,
 finding TEXT NOT NULL, seen_at TEXT NOT NULL
);

CREATE TABLE government_directory_seen (
 directory_url TEXT NOT NULL, generation INTEGER NOT NULL,
 PRIMARY KEY(directory_url,generation)
);

CREATE TABLE government_dataset_seen (
 publisher_id TEXT NOT NULL, dataset_id TEXT NOT NULL, generation INTEGER NOT NULL,
 PRIMARY KEY(publisher_id,dataset_id)
);

-- Views

CREATE VIEW facts_compat AS
SELECT claim.id, resolved.entity_id AS company_id, resolved.model_id AS metric,
  resolved.period, resolved.value, resolved.unit, resolved.scale,
  claim.backend_record_id, claim.source_document_id, claim.source_page, claim.source_bbox,
  claim.fetched_at, claim.record_as_of, claim.adapter_id, claim.adapter_version,
  claim.provenance, json_extract(claim.extra_json, '$.analyst_source') AS analyst_source
FROM resolved_facts resolved JOIN fact_claims claim ON claim.id = resolved.selected_claim_id
WHERE resolved.value IS NOT NULL AND resolved.method <> 'unresolved' AND claim.active = 1
UNION ALL
-- Transitional readers also support legacy fixture/import rows written after
-- this migration. A canonical claim (including an unresolved one) always owns
-- its dimensions; the legacy row cannot override it or hide a disagreement.
SELECT CAST(fact.id AS TEXT), fact.company_id, alias.model_id, fact.period, fact.value,
  fact.unit, fact.scale, fact.backend_record_id, fact.source_document_id, fact.source_page,
  fact.source_bbox, fact.fetched_at, fact.fetched_at, fact.adapter_id, fact.adapter_version,
  fact.provenance, fact.analyst_source
FROM facts fact JOIN model_aliases alias ON alias.alias = lower(replace(trim(fact.metric), ' ', '_'))
WHERE NOT EXISTS (SELECT 1 FROM fact_claims WHERE id = 'legacy:' || fact.id)
  AND NOT EXISTS (SELECT 1 FROM fact_claims_unmapped WHERE id = 'legacy:' || fact.id)
  AND NOT EXISTS (SELECT 1 FROM fact_claims WHERE entity_id = fact.company_id AND model_id = alias.model_id AND period = fact.period);

CREATE VIEW workspace_facts AS
SELECT claim.id, resolved.entity_id AS company_id,
  COALESCE(json_extract(claim.extra_json, '$.legacy_metric'), resolved.model_id) AS metric,
  resolved.period, resolved.value, resolved.unit, claim.backend_record_id,
  claim.source_document_id, claim.source_page, claim.source_bbox, claim.fetched_at,
  json_extract(claim.extra_json, '$.analyst_source') AS analyst_source
FROM resolved_facts resolved JOIN fact_claims claim ON claim.id = resolved.selected_claim_id
WHERE resolved.value IS NOT NULL AND resolved.method <> 'unresolved' AND claim.active = 1
UNION ALL
SELECT fact.id, fact.company_id, fact.metric, fact.period, fact.value, fact.unit,
  fact.backend_record_id, fact.source_document_id, fact.source_page, fact.source_bbox,
  fact.fetched_at, fact.analyst_source
FROM facts fact
WHERE NOT EXISTS (
  SELECT 1 FROM model_aliases alias JOIN fact_claims claim ON claim.model_id = alias.model_id
  WHERE alias.alias = lower(replace(trim(fact.metric), ' ', '_'))
    AND claim.entity_id = fact.company_id AND claim.period = fact.period
);

CREATE VIEW edges_cited AS
SELECT edge.*,
       COALESCE(claim.backend_record_id, edge.backend_record_id) AS citation_record_id,
       COALESCE(claim.record_as_of, edge.fetched_at) AS citation_as_of
FROM edges edge
LEFT JOIN fact_claims claim
  ON instr(edge.backend_record_id, 'reference-hierarchy:') = 1
 AND claim.id = substr(edge.backend_record_id, length('reference-hierarchy:') + 1)
 AND claim.active = 1
 AND claim.source_id = 'gleif'
 AND claim.entity_id = edge.src
 AND claim.value = edge.dst
 AND claim.model_id = edge.kind
 AND claim.source_document_id = edge.source_document_id;

CREATE VIEW pack_current AS
SELECT observation.*
FROM pack_observations observation
WHERE NOT EXISTS (
  SELECT 1 FROM pack_observations newer
  WHERE newer.series_id = observation.series_id
    AND newer.period = observation.period
    AND (
      newer.first_seen_at > observation.first_seen_at OR
      (newer.first_seen_at = observation.first_seen_at AND newer.snapshot_sha256 > observation.snapshot_sha256)
    )
);

-- Indexs

CREATE INDEX idx_facts_lookup ON facts(company_id, metric, period);

CREATE INDEX idx_edges_src ON edges(src, kind, period);

CREATE INDEX idx_edges_dst ON edges(dst, kind, period);

CREATE INDEX idx_run_step_dependencies_run ON run_step_dependencies(run_id, step_id);

CREATE INDEX idx_finding_notes_fingerprint ON finding_notes(finding_fingerprint, created_at);

CREATE INDEX idx_findings_fingerprint ON findings(fingerprint, run_id);

CREATE INDEX idx_thread_blocks_thread ON thread_blocks(thread_id, ordinal);

CREATE UNIQUE INDEX idx_edges_adapter_record
ON edges(adapter_id, adapter_version, backend_record_id, src, dst, kind, period);

CREATE INDEX idx_view_artifacts_thread
  ON view_artifacts(thread_id, created_at, id COLLATE BINARY);

CREATE INDEX idx_egress_log_run_timestamp
  ON egress_log(run_id, timestamp, id);

CREATE UNIQUE INDEX idx_source_coverage_key ON source_coverage(source_id, model_id, COALESCE(entity_id, ''));

CREATE INDEX idx_fact_claims_lookup ON fact_claims(entity_id, model_id, period, basis);

CREATE INDEX idx_fact_claims_source ON fact_claims(source_id, fetched_at);

CREATE INDEX idx_check_results_run ON check_results(check_run_id,family,verdict);

CREATE INDEX idx_disagreements_open ON disagreements(status,entity_id,period);

CREATE INDEX idx_research_answers_thread ON research_answers(thread_id,created_at);

CREATE INDEX currency_reviews_current ON currency_reviews(active,entity_id,model_id);

CREATE INDEX idx_thread_documents_document
  ON thread_documents(document_id, thread_id);

CREATE INDEX idx_thread_messages_thread
  ON thread_messages(thread_id, ordinal);

CREATE INDEX idx_conversation_turns_thread
  ON conversation_turns(thread_id, started_at);

CREATE INDEX idx_automations_due
  ON automations(enabled, next_run_at, id);

CREATE INDEX idx_automation_events_created
  ON automation_events(automation_id, created_at DESC, id);

CREATE INDEX idx_skill_recipes_thread
  ON skill_recipes(thread_id, updated_at DESC, id);

CREATE INDEX idx_chunks_ocr_confidence
  ON chunks(extraction_method, ocr_confidence);

CREATE INDEX idx_opendata_snapshots_connector ON opendata_snapshots(connector_id, retrieved_at);

CREATE INDEX idx_opendata_records_lookup ON opendata_records(subject, metric, period);

CREATE INDEX idx_follow_ups_anchor
  ON follow_ups(anchor_kind, anchor_id, data_epoch, ordinal);

CREATE INDEX idx_follow_up_events_follow_up
  ON follow_up_events(follow_up_id, at);

CREATE INDEX idx_document_jobs_thread
  ON document_jobs(thread_id, created_at DESC, id);

CREATE INDEX idx_document_jobs_resumable
  ON document_jobs(state, created_at, id);

CREATE INDEX idx_document_job_steps_state
  ON document_job_steps(job_id, state, node_id, kind);

CREATE INDEX idx_trend_signals_recent
  ON trend_signals(window_end DESC, universe_id, signal);

CREATE INDEX idx_interest_events_entity
  ON interest_events(entity_id, at DESC, kind);

CREATE INDEX idx_idea_events_entity
  ON idea_events(entity_id, event, at DESC);

CREATE INDEX idx_pasted_tables_thread
  ON pasted_tables(thread_id, created_at DESC, id);

CREATE INDEX idx_threads_visible
  ON threads(archived_at, pinned DESC, updated_at DESC, id);

CREATE INDEX idx_artifacts_thread
  ON artifacts(thread_id, created_at DESC, id);

CREATE INDEX idx_artifacts_document_family
  ON artifacts(document_family_id, document_version DESC, created_at DESC, id);

CREATE INDEX idx_artifacts_visible
  ON artifacts(thread_id, archived_at, created_at DESC, id);

CREATE INDEX idx_trend_articles_latest
ON trend_articles(universe_id, window_end DESC, retrieved_at DESC, rank);

CREATE INDEX idx_interest_topic_events_topic
  ON interest_topic_events(topic, at DESC, kind);

CREATE INDEX idx_idea_screen_observations_latest
  ON idea_screen_observations(entity_id, detector, observed_at DESC, id DESC);

CREATE INDEX idx_universe_company_aliases_universe
  ON universe_company_aliases(universe_id, namespace, value);

CREATE INDEX idx_pack_series_source ON pack_series(source_id, series_id);

CREATE INDEX idx_pack_observations_period ON pack_observations(series_id, period, first_seen_at);

CREATE INDEX idx_dataset_catalogue_source ON dataset_catalogue(source_id, removed_at, dataset_id);

CREATE INDEX idx_dataset_catalogue_publisher ON dataset_catalogue(publisher_id, removed_at, dataset_id);

CREATE INDEX idx_dataset_catalogue_level ON dataset_catalogue(level, removed_at, dataset_id);

CREATE INDEX idx_dataset_tables_dataset ON dataset_tables(dataset_id, resource_id, table_id);

CREATE INDEX idx_thread_state_versions_current
  ON thread_state_versions(thread_id, version DESC);

CREATE INDEX government_queue_pending ON government_discovery_queue(state,priority,publisher_id);

CREATE INDEX government_attempts_publisher ON government_discovery_attempts(publisher_id,id);

-- Triggers

CREATE TRIGGER chunks_ai AFTER INSERT ON chunks BEGIN
  INSERT INTO chunks_fts(rowid, text) VALUES (new.id, new.text);
END;

CREATE TRIGGER chunks_ad AFTER DELETE ON chunks BEGIN
  INSERT INTO chunks_fts(chunks_fts, rowid, text) VALUES('delete', old.id, old.text);
END;

CREATE TRIGGER chunks_au AFTER UPDATE ON chunks BEGIN
  INSERT INTO chunks_fts(chunks_fts, rowid, text) VALUES('delete', old.id, old.text);
  INSERT INTO chunks_fts(rowid, text) VALUES (new.id, new.text);
END;

CREATE TRIGGER currency_decisions_no_update BEFORE UPDATE ON currency_review_decisions
BEGIN SELECT RAISE(ABORT,'Currency decisions are append-only'); END;

CREATE TRIGGER currency_decisions_no_delete BEFORE DELETE ON currency_review_decisions
BEGIN SELECT RAISE(ABORT,'Currency decisions are append-only'); END;

CREATE TRIGGER opendata_snapshots_never_delete
BEFORE DELETE ON opendata_snapshots
BEGIN
  SELECT RAISE(ABORT, 'open-data snapshots are immutable');
END;

CREATE TRIGGER retain_thread_history
BEFORE DELETE ON threads
BEGIN
  SELECT RAISE(ABORT, 'threads are retained; archive the thread instead');
END;

CREATE TRIGGER retain_artifact_history
BEFORE DELETE ON artifacts
BEGIN
  SELECT RAISE(ABORT, 'artifacts are retained; archive the artifact instead');
END;

CREATE TRIGGER trend_signals_never_delete
BEFORE DELETE ON trend_signals
BEGIN
  SELECT RAISE(ABORT, 'trend signals are append-only');
END;

CREATE TRIGGER interest_events_never_delete
BEFORE DELETE ON interest_events
BEGIN
  SELECT RAISE(ABORT, 'interest history is append-only');
END;

CREATE TRIGGER idea_events_never_delete
BEFORE DELETE ON idea_events
BEGIN
  SELECT RAISE(ABORT, 'idea history is append-only');
END;

CREATE TRIGGER trend_articles_never_delete
BEFORE DELETE ON trend_articles
BEGIN
  SELECT RAISE(ABORT, 'trend articles are append-only');
END;

CREATE TRIGGER interest_topic_events_never_delete
BEFORE DELETE ON interest_topic_events
BEGIN
  SELECT RAISE(ABORT, 'topic interest history is append-only');
END;

CREATE TRIGGER thread_documents_record_interest
AFTER INSERT ON thread_documents
WHEN EXISTS(
  SELECT 1 FROM documents document
  WHERE document.id=new.document_id
    AND document.company_id IS NOT NULL AND trim(document.company_id)<>''
)
BEGIN
  INSERT OR IGNORE INTO interest_events(id,entity_id,kind,weight,thread_id,at)
  SELECT 'attachment:' || new.thread_id || ':' || new.document_id,
         document.company_id,'document_attached','4',new.thread_id,new.attached_at
  FROM documents document WHERE document.id=new.document_id;
END;

CREATE TRIGGER thread_grounding_record_entity_interest
AFTER INSERT ON thread_message_grounding
BEGIN
  INSERT OR IGNORE INTO interest_events(id,entity_id,kind,weight,thread_id,at)
  SELECT 'grounding:' || new.message_id || ':' ||
           json_extract(card.value,'$.seriesKey.entityId'),
         json_extract(card.value,'$.seriesKey.entityId'),
         'question_resolved','2',message.thread_id,message.created_at
  FROM thread_messages message
  JOIN json_each(
    CASE WHEN json_valid(new.grounding) THEN new.grounding ELSE '{"cards":[]}' END,
    '$.cards'
  ) card
  WHERE message.id=new.message_id
    AND json_extract(card.value,'$.seriesKey.entityId') IS NOT NULL
    AND trim(json_extract(card.value,'$.seriesKey.entityId'))<>''
  GROUP BY json_extract(card.value,'$.seriesKey.entityId');
END;

CREATE TRIGGER thread_grounding_record_topic_interest
AFTER INSERT ON thread_message_grounding
BEGIN
  INSERT OR IGNORE INTO interest_topic_events(id,topic,kind,weight,thread_id,at)
  SELECT 'grounding-topic:' || new.message_id || ':' ||
           lower(json_extract(card.value,'$.seriesKey.metric')),
         lower(json_extract(card.value,'$.seriesKey.metric')),
         'question_resolved','2',message.thread_id,message.created_at
  FROM thread_messages message
  JOIN json_each(
    CASE WHEN json_valid(new.grounding) THEN new.grounding ELSE '{"cards":[]}' END,
    '$.cards'
  ) card
  WHERE message.id=new.message_id
    AND json_extract(card.value,'$.seriesKey.metric') IS NOT NULL
    AND trim(json_extract(card.value,'$.seriesKey.metric'))<>''
  GROUP BY lower(json_extract(card.value,'$.seriesKey.metric'));
END;

CREATE TRIGGER artifacts_record_entity_interest
AFTER INSERT ON artifacts
BEGIN
  INSERT OR IGNORE INTO interest_events(id,entity_id,kind,weight,thread_id,at)
  SELECT 'artifact:' || new.id || ':' || json_extract(card.value,'$.seriesKey.entityId'),
         json_extract(card.value,'$.seriesKey.entityId'),
         CASE WHEN new.document_template IS NOT NULL THEN 'report_generated' ELSE 'skill_run' END,
         CASE WHEN new.document_template IS NOT NULL THEN '5' ELSE '3' END,
         new.thread_id,new.created_at
  FROM json_each(
    CASE WHEN json_valid(new.dataset) THEN new.dataset ELSE '{"provenance":[]}' END,
    '$.provenance'
  ) card
  WHERE json_extract(card.value,'$.seriesKey.entityId') IS NOT NULL
    AND trim(json_extract(card.value,'$.seriesKey.entityId'))<>''
  GROUP BY json_extract(card.value,'$.seriesKey.entityId');
END;

CREATE TRIGGER artifacts_record_topic_interest
AFTER INSERT ON artifacts
BEGIN
  INSERT OR IGNORE INTO interest_topic_events(id,topic,kind,weight,thread_id,at)
  SELECT 'artifact-topic:' || new.id || ':' || lower(json_extract(card.value,'$.seriesKey.metric')),
         lower(json_extract(card.value,'$.seriesKey.metric')),
         CASE WHEN new.document_template IS NOT NULL THEN 'report_generated' ELSE 'skill_run' END,
         CASE WHEN new.document_template IS NOT NULL THEN '5' ELSE '3' END,
         new.thread_id,new.created_at
  FROM json_each(
    CASE WHEN json_valid(new.dataset) THEN new.dataset ELSE '{"provenance":[]}' END,
    '$.provenance'
  ) card
  WHERE json_extract(card.value,'$.seriesKey.metric') IS NOT NULL
    AND trim(json_extract(card.value,'$.seriesKey.metric'))<>''
  GROUP BY lower(json_extract(card.value,'$.seriesKey.metric'));

  INSERT OR IGNORE INTO interest_topic_events(id,topic,kind,weight,thread_id,at)
  VALUES(
    'artifact-skill:' || new.id,
    lower(new.skill_id),
    CASE WHEN new.document_template IS NOT NULL THEN 'report_generated' ELSE 'skill_run' END,
    CASE WHEN new.document_template IS NOT NULL THEN '5' ELSE '3' END,
    new.thread_id,new.created_at
  );
END;

CREATE TRIGGER idea_screen_observations_never_delete
BEFORE DELETE ON idea_screen_observations
BEGIN
  SELECT RAISE(ABORT, 'idea screen observations are append-only');
END;

CREATE TRIGGER pack_observations_never_delete
BEFORE DELETE ON pack_observations
BEGIN
  SELECT RAISE(ABORT, 'Saudi pack observations are immutable');
END;

CREATE TRIGGER pack_observations_never_update
BEFORE UPDATE ON pack_observations
BEGIN
  SELECT RAISE(ABORT, 'Saudi pack observations are immutable');
END;

CREATE TRIGGER pack_revisions_never_delete
BEFORE DELETE ON pack_revisions
BEGIN
  SELECT RAISE(ABORT, 'Saudi pack revisions are immutable');
END;

CREATE TRIGGER pack_derived_never_delete
BEFORE DELETE ON pack_derived
BEGIN
  SELECT RAISE(ABORT, 'Saudi pack derivations are immutable');
END;

CREATE TRIGGER registry_entries_never_delete BEFORE DELETE ON registry_entries BEGIN SELECT RAISE(ABORT, 'Saudi register snapshots are immutable'); END;

CREATE TRIGGER library_meta_never_delete BEFORE DELETE ON library_meta BEGIN SELECT RAISE(ABORT, 'Saudi library versions are immutable'); END;

CREATE TRIGGER library_anchors_never_delete BEFORE DELETE ON library_anchors BEGIN SELECT RAISE(ABORT, 'Saudi library anchors are immutable'); END;

CREATE TRIGGER library_passages_ai AFTER INSERT ON library_passages BEGIN INSERT INTO library_passages_fts(rowid,text) VALUES(new.id,new.text); END;

CREATE TRIGGER library_passages_never_delete BEFORE DELETE ON library_passages BEGIN SELECT RAISE(ABORT, 'Saudi library passages are immutable'); END;

CREATE TRIGGER dataset_catalogue_ai AFTER INSERT ON dataset_catalogue BEGIN
  INSERT INTO dataset_catalogue_fts(
    dataset_id,title_en,title_ar,description_en,description_ar,
    publisher_name_en,publisher_name_ar,categories,tags
  ) VALUES(
    new.dataset_id,new.title_en,new.title_ar,new.description_en,new.description_ar,
    new.publisher_name_en,new.publisher_name_ar,new.categories_json,new.tags_json
  );
END;

CREATE TRIGGER dataset_catalogue_au AFTER UPDATE ON dataset_catalogue BEGIN
  DELETE FROM dataset_catalogue_fts WHERE dataset_id=old.dataset_id;
  INSERT INTO dataset_catalogue_fts(
    dataset_id,title_en,title_ar,description_en,description_ar,
    publisher_name_en,publisher_name_ar,categories,tags
  ) VALUES(
    new.dataset_id,new.title_en,new.title_ar,new.description_en,new.description_ar,
    new.publisher_name_en,new.publisher_name_ar,new.categories_json,new.tags_json
  );
END;

CREATE TRIGGER dataset_catalogue_never_delete BEFORE DELETE ON dataset_catalogue BEGIN
  SELECT RAISE(ABORT, 'Saudi catalogue rows are immutable; set removed_at instead');
END;

CREATE TRIGGER catalogue_snapshots_never_update BEFORE UPDATE ON catalogue_snapshots BEGIN
  SELECT RAISE(ABORT, 'Saudi catalogue snapshots are immutable');
END;

CREATE TRIGGER catalogue_snapshots_never_delete BEFORE DELETE ON catalogue_snapshots BEGIN
  SELECT RAISE(ABORT, 'Saudi catalogue snapshots are immutable');
END;

CREATE TRIGGER dataset_tables_never_update BEFORE UPDATE ON dataset_tables BEGIN
  SELECT RAISE(ABORT, 'Saudi dataset table profiles are immutable');
END;

CREATE TRIGGER dataset_tables_never_delete BEFORE DELETE ON dataset_tables BEGIN
  SELECT RAISE(ABORT, 'Saudi dataset table profiles are immutable');
END;

CREATE TRIGGER dataset_rows_never_update BEFORE UPDATE ON dataset_rows BEGIN
  SELECT RAISE(ABORT, 'Saudi dataset rows are immutable');
END;

CREATE TRIGGER dataset_rows_never_delete BEFORE DELETE ON dataset_rows BEGIN
  SELECT RAISE(ABORT, 'Saudi dataset rows are immutable');
END;

CREATE TRIGGER thread_state_versions_never_update
  BEFORE UPDATE ON thread_state_versions BEGIN
  SELECT RAISE(ABORT, 'thread state history is append-only');
END;

CREATE TRIGGER thread_state_versions_never_delete
  BEFORE DELETE ON thread_state_versions BEGIN
  SELECT RAISE(ABORT, 'thread state history is append-only');
END;

CREATE TRIGGER thread_message_resolution_never_update
  BEFORE UPDATE ON thread_message_resolution BEGIN
  SELECT RAISE(ABORT, 'turn resolutions are append-only');
END;

CREATE TRIGGER thread_message_resolution_never_delete
  BEFORE DELETE ON thread_message_resolution BEGIN
  SELECT RAISE(ABORT, 'turn resolutions are append-only');
END;

CREATE TRIGGER thread_message_context_trace_never_update
  BEFORE UPDATE ON thread_message_context_trace BEGIN
  SELECT RAISE(ABORT, 'context traces are append-only');
END;

CREATE TRIGGER thread_message_context_trace_never_delete
  BEFORE DELETE ON thread_message_context_trace BEGIN
  SELECT RAISE(ABORT, 'context traces are append-only');
END;

-- Defaults for a new workspace
INSERT INTO app_metadata(key,value) VALUES('schema_lineage','integrity_conversation_v1');
INSERT INTO data_epoch(id,value) VALUES(1,0);
INSERT INTO review_thresholds (key, value, unit, description, updated_at) VALUES
  ('eps_tolerance', '0.005', 'absolute', 'Allowed EPS recomputation difference', 0),
  ('beneish_m_flag', '-1.78', 'score', 'Beneish M-score review threshold', 0),
  ('altman_safe', '2.6', 'score', 'Altman Z-double-prime safe-band floor', 0),
  ('altman_distress', '1.1', 'score', 'Altman Z-double-prime distress-band ceiling', 0),
  ('benford_minimum_values', '300', 'count', 'Minimum independent values for a Benford screen', 0),
  ('benford_close', '0.006', 'mad', 'Benford close-conformity upper bound', 0),
  ('benford_acceptable', '0.012', 'mad', 'Benford acceptable-conformity upper bound', 0),
  ('benford_marginal', '0.015', 'mad', 'Benford marginal-conformity upper bound', 0),
  ('receivables_growth_gap', '10', 'percentage_points', 'Receivables growth above revenue growth', 0),
  ('dso_rise', '5', 'days', 'Days-sales-outstanding increase review threshold', 0),
  ('cash_conversion_fall', '0.2', 'multiple', 'Cash-conversion decline review threshold', 0),
  ('maturity_share', '0.4', 'ratio', 'Debt due within twelve months review threshold', 0),
  ('cash_cover', '1', 'ratio', 'Cash cover threshold for refinancing review', 0),
  ('covenant_headroom', '0.1', 'ratio', 'Low covenant-headroom threshold', 0),
  ('related_party_share', '0.1', 'ratio', 'Related-party concentration review threshold', 0);
INSERT INTO idea_preferences(key, value, updated_at) VALUES
  ('enabled', 'true', unixepoch()),
  ('use_history', 'true', unixepoch()),
  ('use_trends', 'true', unixepoch()),
  ('refresh', 'on_launch', unixepoch()),
  ('history_since', '0', unixepoch());
