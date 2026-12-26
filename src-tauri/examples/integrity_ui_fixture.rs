//! Generate synthetic UI-review data through the actual native check/research code.
//! Uses in-memory stores only. No network, credentials or user data are accessed.
use base64::Engine;
use chrono::Utc;
use nikti_lib::{
    checks, commands,
    contracts::{NewThreadInput, ThreadKind},
    index::database::Database,
    models::{self, store},
    research,
    runtime::{terminal, threads},
    sources::{
        self,
        connector::{self, RawPayload},
    },
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = Database::open_in_memory()?;
    db.with_connection(|c|c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('demo','company','Synthetic North Industries',1)",[]))?;
    let mut claims = Vec::new();
    for (source, model, value) in [
        ("local_pdf", "income_statement.revenue", "100.001"),
        ("sec_edgar", "income_statement.revenue", "99.999"),
        ("local_pdf", "income_statement.cost_of_revenue", "60"),
        ("local_pdf", "income_statement.gross_profit", "40.001"),
    ] {
        let bytes = format!("Synthetic UI-review fixture: {source}").into_bytes();
        let raw = RawPayload {
            content_hash: hex::encode(Sha256::digest(&bytes)),
            bytes,
            url: "https://example.invalid/synthetic-ui-fixture".into(),
            etag: None,
            content_type: "application/json".into(),
            fetched_at: Utc::now(),
            cache_hit: true,
            warning: None,
        };
        let claim = connector::claim(
            source,
            "demo".into(),
            model,
            "2026Q3".into(),
            value.into(),
            "USD".into(),
            Some("USD".into()),
            format!("synthetic:{source}:{model}"),
            raw.fetched_at,
            raw.fetched_at,
            &raw,
            BTreeMap::new(),
        );
        db.with_connection(|c| {
            c.execute("INSERT OR IGNORE INTO documents(id,source,company_id,content_hash,fetched_at) VALUES(?1,'local','demo',?2,?3)",rusqlite::params![claim.citation.document_id,raw.content_hash,raw.fetched_at.timestamp()])?;
            store::persist_claim(c,&claim)
        })?;
        claims.push(claim);
    }
    db.with_connection(|c| store::refresh_resolutions(c, Utc::now().timestamp()))?;
    let scope = checks::suite::Scope {
        portfolio: "demo".into(),
        periods: 4,
    };
    let suite = checks::suite::builtin("quarterly_close", scope.clone())?;
    let run = checks::engine::execute(&db, &suite, Utc::now(), None)?;
    let thread = threads::create(
        &db,
        NewThreadInput {
            title: "Synthetic evidence review".into(),
            scope: "demo".into(),
            kind: ThreadKind::Terminal,
            period: Some("2026Q3".into()),
        },
    )?;
    let block = terminal::execute_and_persist(
        &db,
        thread.id,
        "DEMO RECON income_statement.revenue",
        "DEMO RECON income_statement.revenue",
    )?;
    let answer = research::compose::build(&db, &db, thread.id, block.id, None, false)?;
    let chart_block =
        terminal::execute_and_persist(&db, thread.id, "DEMO FA | chart", "DEMO FA | chart")?;
    let traces = claims
        .iter()
        .map(|claim| commands::trace(&db, &claim.id, None).map(|trace| (claim.id.clone(), trace)))
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    let mut citations = claims
        .iter()
        .map(|claim| {
            commands::inspect_citation(&db, &claim.citation, false)
                .map(|details| (claim.citation.document_id.clone(), details))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    let docx_root = tempfile::tempdir()?;
    let mut original = std::io::Cursor::new(Vec::new());
    docx_rs::Docx::new()
        .add_paragraph(
            docx_rs::Paragraph::new()
                .add_run(docx_rs::Run::new().add_text("Revenue FY2025 SAR 1,200.001 millions")),
        )
        .add_paragraph(
            docx_rs::Paragraph::new().add_run(docx_rs::Run::new().add_text(
                "Synthetic memo for local evidence verification. Original figures are preserved.",
            )),
        )
        .build()
        .pack(&mut original)?;
    let imported = nikti_lib::runtime::pdf::import(
        &db,
        docx_root.path(),
        "synthetic-memo.docx",
        "demo",
        &original.into_inner(),
        0,
        vec![],
    )?;
    let docx_citation = db.with_connection(|c| c.query_row("SELECT d.backend_record_id,c.page,c.bbox FROM documents d JOIN chunks c ON c.document_id=d.id WHERE d.id=?1 ORDER BY c.ordinal LIMIT 1",[&imported.document_id],|r| Ok(nikti_lib::contracts::Citation {
        document_id:imported.document_id.clone(),backend_record_id:r.get(0)?,page:r.get(1)?,bbox:serde_json::from_str(&r.get::<_,String>(2)?).map_err(store::json_error)?,record_as_of:Utc::now()
    })))?;
    citations.insert(
        imported.document_id.clone(),
        commands::inspect_citation(&db, &docx_citation, false)?,
    );
    let docx_bytes =
        nikti_lib::runtime::pdf::read_bytes(&db, docx_root.path(), &imported.document_id)?;
    let fixture = serde_json::json!({
        "suite":suite.manifest(),"run":run,"coverage":sources::coverage::check_coverage(&db,"demo")?,
        "freshness":sources::coverage::freshness_map(&db,Utc::now())?,"matrix":sources::coverage::source_matrix(&db,Some("demo"))?,
        "disagreements":models::decisions::list(&db,None)?,"traces":traces,"citations":citations,"answer":answer,"threadId":thread.id,"blockId":block.id,
        "chart": chart_block.output.chart,
        "docx": {"citation":docx_citation,"pdfBase64":base64::engine::general_purpose::STANDARD.encode(docx_bytes)}
    });
    let path = std::env::args().nth(1).ok_or("Pass the output JSON path")?;
    std::fs::write(path, serde_json::to_vec_pretty(&fixture)?)?;
    Ok(())
}
