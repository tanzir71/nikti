-- Initial reference schema. The caller owns the transaction and user_version.

-- Tables

CREATE TABLE app_metadata(key TEXT PRIMARY KEY COLLATE BINARY, value TEXT NOT NULL);

CREATE TABLE entities (
 id TEXT PRIMARY KEY COLLATE BINARY, kind TEXT NOT NULL, canonical_name TEXT NOT NULL,
 aliases TEXT NOT NULL DEFAULT '[]', external_ids TEXT NOT NULL DEFAULT '{}',
 in_portfolio INTEGER NOT NULL DEFAULT 0 CHECK(in_portfolio=0), origin TEXT NOT NULL
);

CREATE TABLE documents (
 id TEXT PRIMARY KEY COLLATE BINARY, source TEXT NOT NULL DEFAULT 'public', company_id TEXT,
 relative_path TEXT, backend_record_id TEXT, content_hash TEXT NOT NULL, etag TEXT,
 page_count INTEGER, indexed_at INTEGER, fetched_at INTEGER, stale INTEGER NOT NULL DEFAULT 0,
 source_url TEXT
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

CREATE TABLE fetch_log (
 id TEXT PRIMARY KEY COLLATE BINARY, source_id TEXT NOT NULL REFERENCES sources(id),
 url_host TEXT NOT NULL, requested_at INTEGER NOT NULL, status INTEGER, bytes INTEGER,
 cache_hit INTEGER NOT NULL DEFAULT 0 CHECK(cache_hit IN (0,1)),
 outcome TEXT NOT NULL CHECK(outcome IN ('ok','rate_limited','drift','error','offline')),
 error_code TEXT
, url TEXT NOT NULL DEFAULT '');

CREATE TABLE response_cache (
 source_id TEXT NOT NULL REFERENCES sources(id), cache_key TEXT NOT NULL,
 payload BLOB NOT NULL, content_hash TEXT NOT NULL, etag TEXT, content_type TEXT NOT NULL,
 fetched_at INTEGER NOT NULL, record_as_of INTEGER,
 PRIMARY KEY(source_id,cache_key)
);

CREATE TABLE source_failures (
 source_id TEXT NOT NULL REFERENCES sources(id), cache_key TEXT NOT NULL,
 reason TEXT NOT NULL, observed_at INTEGER NOT NULL,
 PRIMARY KEY(source_id,cache_key)
);

CREATE TABLE entity_alias_candidates (
 id TEXT PRIMARY KEY COLLATE BINARY, entity_id TEXT NOT NULL REFERENCES entities(id),
 alias TEXT NOT NULL, source_id TEXT NOT NULL REFERENCES sources(id),
 citation TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending',
 decided_by TEXT, decided_at INTEGER
);

CREATE TABLE edges (
 id INTEGER PRIMARY KEY, src TEXT NOT NULL REFERENCES entities(id), dst TEXT NOT NULL REFERENCES entities(id),
 kind TEXT NOT NULL, source_id TEXT NOT NULL REFERENCES sources(id),
 record_as_of INTEGER NOT NULL, citation TEXT NOT NULL,
 UNIQUE(src,dst,kind,source_id,record_as_of)
);

CREATE TABLE check_runs (
 id TEXT PRIMARY KEY COLLATE BINARY, run_id TEXT,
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
 id TEXT PRIMARY KEY COLLATE BINARY,thread_id TEXT NOT NULL,
 block_id TEXT,payload TEXT NOT NULL,fingerprint TEXT NOT NULL,created_at INTEGER NOT NULL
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

CREATE TABLE opendata_snapshots (
  sha256 TEXT PRIMARY KEY COLLATE BINARY,
  connector_id TEXT NOT NULL,
  url TEXT NOT NULL,
  status INTEGER,
  content_type TEXT NOT NULL,
  byte_len INTEGER NOT NULL CHECK(byte_len >= 0),
  payload BLOB NOT NULL,
  retrieved_at INTEGER NOT NULL,
  origin TEXT NOT NULL DEFAULT 'network' CHECK(origin IN ('network','user_import','bundled_seed'))
);

CREATE TABLE opendata_records (
  id TEXT PRIMARY KEY COLLATE BINARY,
  connector_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  entity_id TEXT,
  subject TEXT NOT NULL,
  metric TEXT NOT NULL,
  period TEXT NOT NULL,
  value TEXT NOT NULL,
  unit TEXT,
  provenance_json TEXT NOT NULL,
  snapshot_sha256 TEXT NOT NULL REFERENCES opendata_snapshots(sha256),
  created_at INTEGER NOT NULL
);

CREATE TABLE entity_identifiers (
  entity_id TEXT NOT NULL,
  scheme TEXT NOT NULL CHECK(scheme IN ('lei','wikidata','cik','isin','tadawul','cr')),
  value TEXT NOT NULL,
  source TEXT NOT NULL,
  confidence TEXT NOT NULL,
  reviewed INTEGER NOT NULL DEFAULT 0 CHECK(reviewed IN (0,1)),
  created_at INTEGER NOT NULL,
  PRIMARY KEY(entity_id, scheme, value)
);

CREATE TABLE source_preferences (
  connector_id TEXT PRIMARY KEY,
  enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
  updated_at INTEGER NOT NULL
);

CREATE TABLE open_data_settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE thread_message_fetch_reports (
  message_id TEXT PRIMARY KEY,
  report_json TEXT NOT NULL,
  created_at INTEGER NOT NULL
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
  label_en TEXT NOT NULL, label_ar TEXT,
  freq TEXT NOT NULL CHECK(freq IN ('A','H','Q','M','W','D')),
  value_kind TEXT NOT NULL CHECK(value_kind IN ('index','percent','fraction','amount','count','ratio')),
  unit TEXT, scale INTEGER NOT NULL DEFAULT 0, base_period TEXT,
  display_precision INTEGER NOT NULL,
  publisher TEXT NOT NULL, publisher_ar TEXT, aggregator TEXT, publisher_link TEXT,
  facets_json TEXT NOT NULL DEFAULT '{}', notes_json TEXT NOT NULL DEFAULT '[]',
  cadence TEXT NOT NULL, grace TEXT NOT NULL, first_period TEXT, last_period TEXT
);

CREATE TABLE pack_observations (
  series_id TEXT NOT NULL REFERENCES pack_series(series_id), period TEXT NOT NULL,
  value TEXT NOT NULL, snapshot_sha256 TEXT NOT NULL REFERENCES opendata_snapshots(sha256),
  locator TEXT NOT NULL, first_seen_at INTEGER NOT NULL,
  PRIMARY KEY(series_id, period, snapshot_sha256)
);

CREATE TABLE pack_revisions (
  series_id TEXT NOT NULL, period TEXT NOT NULL, old_value TEXT NOT NULL, new_value TEXT NOT NULL,
  old_snapshot TEXT NOT NULL, new_snapshot TEXT NOT NULL, detected_at INTEGER NOT NULL,
  PRIMARY KEY(series_id, period, old_snapshot, new_snapshot)
);

CREATE TABLE pack_derived (
  series_id TEXT NOT NULL, period TEXT NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL,
  formula TEXT NOT NULL, inputs_json TEXT NOT NULL, epoch INTEGER NOT NULL,
  PRIMARY KEY(series_id, period, kind, epoch)
);

CREATE TABLE pack_reconciliations (
  concept_id TEXT NOT NULL, period TEXT NOT NULL, series_a TEXT NOT NULL, value_a TEXT NOT NULL,
  series_b TEXT NOT NULL, value_b TEXT NOT NULL,
  verdict TEXT NOT NULL CHECK(verdict IN ('match','within_tolerance','mismatch')),
  tolerance TEXT NOT NULL, checked_at INTEGER NOT NULL,
  PRIMARY KEY(concept_id, period, series_a, series_b, checked_at)
);

CREATE TABLE pack_readiness (
  concept_id TEXT NOT NULL, facet_key TEXT NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('ready','partial','stale','missing')),
  best_series_id TEXT, last_period TEXT, n_periods INTEGER NOT NULL DEFAULT 0, epoch INTEGER NOT NULL,
  PRIMARY KEY(concept_id, facet_key)
);

CREATE TABLE registry_entries (
  registry_id TEXT NOT NULL, entry_key TEXT NOT NULL, name_en TEXT, name_ar TEXT,
  category TEXT, licence_no TEXT, status TEXT, raw_json TEXT NOT NULL,
  snapshot_sha256 TEXT NOT NULL REFERENCES opendata_snapshots(sha256), retrieved_at INTEGER NOT NULL,
  PRIMARY KEY(registry_id, entry_key, snapshot_sha256)
);

CREATE TABLE library_meta (
  document_id TEXT PRIMARY KEY, pack_id TEXT NOT NULL, doc_type TEXT NOT NULL, issuer TEXT NOT NULL,
  period TEXT, language TEXT NOT NULL, url TEXT NOT NULL, canonical_url TEXT,
  sha256 TEXT NOT NULL, version_date TEXT, supersedes TEXT
);

CREATE TABLE library_anchors (
  document_id TEXT NOT NULL, kind TEXT NOT NULL, label TEXT NOT NULL,
  page INTEGER NOT NULL, bbox TEXT, ord INTEGER NOT NULL,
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

CREATE VIEW pack_current AS
SELECT observation.* FROM pack_observations observation
WHERE NOT EXISTS (
  SELECT 1 FROM pack_observations newer
  WHERE newer.series_id=observation.series_id AND newer.period=observation.period
    AND (newer.first_seen_at>observation.first_seen_at OR (newer.first_seen_at=observation.first_seen_at AND newer.snapshot_sha256>observation.snapshot_sha256))
);

-- Indexs

CREATE UNIQUE INDEX idx_source_coverage_key ON source_coverage(source_id, model_id, COALESCE(entity_id, ''));

CREATE INDEX idx_fact_claims_lookup ON fact_claims(entity_id, model_id, period, basis);

CREATE INDEX idx_fact_claims_source ON fact_claims(source_id, fetched_at);

CREATE INDEX idx_fetch_log_source ON fetch_log(source_id,requested_at);

CREATE INDEX idx_check_results_run ON check_results(check_run_id,family,verdict);

CREATE INDEX idx_disagreements_open ON disagreements(status,entity_id,period);

CREATE INDEX idx_research_answers_thread ON research_answers(thread_id,created_at);

CREATE INDEX currency_reviews_current ON currency_reviews(active,entity_id,model_id);

CREATE INDEX idx_opendata_snapshots_connector ON opendata_snapshots(connector_id, retrieved_at);

CREATE INDEX idx_opendata_records_lookup ON opendata_records(subject, metric, period);

CREATE INDEX idx_pack_series_source ON pack_series(source_id, series_id);

CREATE INDEX idx_pack_observations_period ON pack_observations(series_id, period, first_seen_at);

CREATE INDEX idx_dataset_catalogue_source ON dataset_catalogue(source_id, removed_at, dataset_id);

CREATE INDEX idx_dataset_catalogue_publisher ON dataset_catalogue(publisher_id, removed_at, dataset_id);

CREATE INDEX idx_dataset_catalogue_level ON dataset_catalogue(level, removed_at, dataset_id);

CREATE INDEX idx_dataset_tables_dataset ON dataset_tables(dataset_id, resource_id, table_id);

CREATE INDEX government_queue_pending ON government_discovery_queue(state,priority,publisher_id);

CREATE INDEX government_attempts_publisher ON government_discovery_attempts(publisher_id,id);

-- Triggers

CREATE TRIGGER currency_decisions_no_update BEFORE UPDATE ON currency_review_decisions
BEGIN SELECT RAISE(ABORT,'Currency decisions are append-only'); END;

CREATE TRIGGER currency_decisions_no_delete BEFORE DELETE ON currency_review_decisions
BEGIN SELECT RAISE(ABORT,'Currency decisions are append-only'); END;

CREATE TRIGGER fetch_log_never_delete
BEFORE DELETE ON fetch_log
BEGIN
  SELECT RAISE(ABORT, 'public egress history is append-only');
END;

CREATE TRIGGER opendata_snapshots_never_delete
BEFORE DELETE ON opendata_snapshots
BEGIN
  SELECT RAISE(ABORT, 'open-data snapshots are immutable');
END;

CREATE TRIGGER pack_observations_never_delete BEFORE DELETE ON pack_observations BEGIN SELECT RAISE(ABORT, 'Saudi pack observations are immutable'); END;

CREATE TRIGGER pack_observations_never_update BEFORE UPDATE ON pack_observations BEGIN SELECT RAISE(ABORT, 'Saudi pack observations are immutable'); END;

CREATE TRIGGER pack_revisions_never_delete BEFORE DELETE ON pack_revisions BEGIN SELECT RAISE(ABORT, 'Saudi pack revisions are immutable'); END;

CREATE TRIGGER pack_derived_never_delete BEFORE DELETE ON pack_derived BEGIN SELECT RAISE(ABORT, 'Saudi pack derivations are immutable'); END;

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
