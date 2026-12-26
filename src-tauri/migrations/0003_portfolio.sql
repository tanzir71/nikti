-- Analyst assessments never alter the fact selected for a calculation.
CREATE TABLE resolution_decisions_v3 (
  id TEXT PRIMARY KEY COLLATE BINARY,
  disagreement_id TEXT REFERENCES disagreements(id),
  selected_claim_id TEXT REFERENCES fact_claims(id),
  input_fingerprint TEXT NOT NULL,
  reason TEXT NOT NULL CHECK(length(trim(reason))>0),
  decided_by TEXT NOT NULL,
  decided_at INTEGER NOT NULL,
  action TEXT NOT NULL CHECK(action IN ('select','accept','review')),
  ledger_id TEXT,
  assessment TEXT CHECK(assessment IN ('supported','disputed','contradicted','unverified','dismissed')),
  CHECK((action='review' AND ledger_id IS NOT NULL AND assessment IS NOT NULL)
     OR (action IN ('select','accept') AND disagreement_id IS NOT NULL AND ledger_id IS NULL))
);
INSERT INTO resolution_decisions_v3
  (id,disagreement_id,selected_claim_id,input_fingerprint,reason,decided_by,decided_at,action)
  SELECT id,disagreement_id,selected_claim_id,input_fingerprint,reason,decided_by,decided_at,action
  FROM resolution_decisions;
DROP TABLE resolution_decisions;
ALTER TABLE resolution_decisions_v3 RENAME TO resolution_decisions;
CREATE INDEX idx_claim_assessments ON resolution_decisions(ledger_id,decided_at);

CREATE TABLE claim_tracking (
  ledger_id TEXT PRIMARY KEY,
  entity_id TEXT NOT NULL,
  model_id TEXT NOT NULL,
  period TEXT NOT NULL,
  last_input TEXT,
  status TEXT NOT NULL DEFAULT 'unverified',
  checked_at INTEGER,
  changed_at INTEGER
);

-- Only explicit, indexed statements are considered. Extraction may supply the
-- text span, but the literal must occur on its source page.
CREATE TABLE claim_annotations (
  assertion_id TEXT PRIMARY KEY REFERENCES document_claims(id) ON DELETE CASCADE,
  source_label TEXT,
  forecast INTEGER NOT NULL DEFAULT 0 CHECK(forecast IN (0,1)),
  cause_mismatch TEXT,
  reading TEXT
);

CREATE VIEW ledger_inputs AS
  SELECT 'assertion/'||a.id AS id,
         json_extract(a.payload,'$.entityId') AS entity_id,
         json_extract(a.payload,'$.modelId') AS model_id,
         json_extract(a.payload,'$.period') AS period,
         json_extract(a.payload,'$.value') AS value,
         json_extract(a.payload,'$.unit') AS unit,
         json_extract(a.payload,'$.scale') AS scale,
         a.document_id AS document_id,
         json_extract(a.payload,'$.citation.page') AS page,
         json_extract(a.payload,'$.sourceSpan') AS wording,
         coalesce(n.source_label,d.relative_path,'Document') AS source,
         n.cause_mismatch AS cause,
         n.reading AS reading,
         (coalesce(n.forecast,0) OR lower(json_extract(a.payload,'$.sourceSpan')) LIKE '%we expect %'
           OR lower(json_extract(a.payload,'$.sourceSpan')) LIKE '%guidance %'
           OR lower(json_extract(a.payload,'$.sourceSpan')) LIKE '%forecast %') AS forecast,
         NULL AS basis, NULL AS currency,
         a.extracted_at AS created_at
    FROM document_claims a JOIN documents d ON a.document_id=d.id
    LEFT JOIN claim_annotations n ON n.assertion_id=a.id
    WHERE d.stale=0
      AND instr(json_extract(a.payload,'$.sourceSpan'),json_extract(a.payload,'$.value'))>0
      AND EXISTS(SELECT 1 FROM chunks c WHERE c.document_id=d.id
          AND c.page=json_extract(a.payload,'$.citation.page')
          AND instr(c.text,json_extract(a.payload,'$.sourceSpan'))>0)
  UNION ALL
  SELECT 'fact/'||f.id,f.entity_id,f.model_id,f.period,f.value,f.unit,f.scale,
         f.source_document_id,f.source_page,NULL,f.source_id,NULL,NULL,
         coalesce(json_extract(f.extra_json,'$.kind')='forecast',0),f.basis,f.currency,f.fetched_at
    FROM fact_claims f JOIN documents d ON f.source_document_id=d.id
    WHERE f.active=1 AND d.stale=0;

CREATE INDEX idx_claim_comparison ON fact_claims(entity_id,model_id,period,active,authority);
CREATE INDEX idx_claim_spans ON chunks(document_id,page);
CREATE INDEX idx_checks_for_entity ON check_results(json_extract(subject,'$.entityId'),json_extract(subject,'$.modelId'),json_extract(subject,'$.period'));

-- Show resolved statements and legacy imported figures. A disputed source
-- cannot replace an unresolved standard-model cell.
CREATE VIEW company_observations AS
 SELECT f.id,f.entity_id AS company,f.model_id AS model,f.period,f.value,f.unit,f.scale,
        f.source_document_id AS document,f.source_page AS page,f.restatement_index>0 AS restated,
        f.basis,f.currency,f.backend_record_id AS record
 FROM fact_claims f JOIN resolved_facts r ON r.entity_id=f.entity_id AND r.model_id=f.model_id
   AND r.period=f.period AND r.basis=f.basis AND r.currency=f.currency
 WHERE f.active=1 AND r.method<>'unresolved' AND r.value IS NOT NULL AND f.id=coalesce(r.selected_claim_id,(
   SELECT min(p.id) FROM fact_claims p WHERE p.entity_id=f.entity_id AND p.model_id=f.model_id
   AND p.period=f.period AND p.basis=f.basis AND p.currency=f.currency AND p.active=1 AND p.value=r.value))
 UNION ALL
 SELECT 'source/'||f.id,f.company_id,coalesce(a.model_id,f.metric),f.period,f.value,f.unit,f.scale,
        f.source_document_id,f.source_page,0,'consolidated',coalesce(f.unit,'UNSPECIFIED'),f.backend_record_id
 FROM facts f LEFT JOIN model_aliases a ON a.alias=f.metric
 WHERE NOT EXISTS(SELECT 1 FROM resolved_facts r WHERE r.entity_id=f.company_id
    AND r.model_id=coalesce(a.model_id,f.metric) AND r.period=f.period)
 AND NOT EXISTS(SELECT 1 FROM disagreements d WHERE d.entity_id=f.company_id AND d.model_id=coalesce(a.model_id,f.metric)
    AND d.period=f.period AND d.status='open');
