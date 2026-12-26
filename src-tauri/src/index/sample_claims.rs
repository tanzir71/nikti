//! A fictional briefing in the isolated sample database. Numbers are seeded
//! alongside the sample workbook and never enter the user's portfolio.
use crate::{
    checks::claim::ClaimAssertion,
    contracts::{BBox, Citation},
    models::store::json_error,
};
use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};

pub(super) fn seed(db: &Connection) -> rusqlite::Result<()> {
    const DOC: &str = "demo-meridian-briefing";
    const COMPANY: &str = "sample-meridian-materials";
    if db
        .prepare("SELECT 1 FROM documents WHERE id=?1")?
        .exists([DOC])?
    {
        return Ok(());
    }
    let tx = db.unchecked_transaction()?;
    let now = chrono::Utc::now();
    let model: String = tx.query_row(
        "SELECT model_id FROM fact_claims WHERE id='sample-claim-revenue-filing'",
        [],
        |r| r.get(0),
    )?;
    let bounds = BBox {
        x1: 0.,
        y1: 0.,
        x2: 1.,
        y2: 1.,
    };
    tx.execute("UPDATE fact_claims SET source_bbox=?1 WHERE adapter_id='sample-fixture' AND source_bbox='{}'",
        [serde_json::to_string(&bounds).map_err(json_error)?])?;
    let rows = [
        (
            "pricing",
            "FY2024",
            "521000000",
            "Revenue reached SAR 521000000 entirely through pricing.",
            Some(
                "The filing gives total revenue. The briefing also reports a contribution from volume, so the pricing-only explanation is disputed.",
            ),
        ),
        (
            "estimate",
            "FY2024",
            "519000000",
            "The preliminary release reported SAR 519000000 in revenue.",
            None,
        ),
        (
            "reported",
            "FY2024",
            "521000000",
            "The annual report shows SAR 521000000 in revenue.",
            None,
        ),
        (
            "outlook",
            "FY2025",
            "550000000",
            "We expect revenue of SAR 550000000 next year.",
            None,
        ),
    ];
    let body = rows
        .iter()
        .map(|r| r.3)
        .chain(["Higher shipment volume contributed to the increase."])
        .collect::<Vec<_>>()
        .join("\n");
    let hash = hex::encode(Sha256::digest(body.as_bytes()));
    tx.execute("INSERT INTO documents(id,source,company_id,content_hash,indexed_at,page_count) VALUES(?1,'local',?2,?3,?4,0)",
        params![DOC, COMPANY, hash, now.timestamp()])?;
    tx.execute(
        "INSERT INTO chunks(document_id,ordinal,text,page,bbox,section,token_count,content_hash)
        VALUES(?1,0,?2,1,?3,'Fictional briefing',?4,?5)",
        params![
            DOC,
            body,
            serde_json::to_string(&bounds).map_err(json_error)?,
            body.split_whitespace().count(),
            hash
        ],
    )?;
    for (key, period, value, span, mismatch) in rows {
        let id = format!("briefing-{key}");
        let assertion = ClaimAssertion {
            entity_id: COMPANY.into(),
            model_id: model.clone(),
            period: period.into(),
            value: value.into(),
            unit: Some("SAR".into()),
            scale: Some(0),
            source_span: span.into(),
            citation: Citation {
                document_id: DOC.into(),
                backend_record_id: id.clone(),
                page: 1,
                bbox: bounds.clone(),
                record_as_of: now,
            },
        };
        let payload = serde_json::to_string(&assertion).map_err(json_error)?;
        tx.execute("INSERT INTO document_claims(id,document_id,payload,input_fingerprint,extractor_model,extracted_at)
             VALUES(?1,?2,?3,?4,'sample-fixture',?5)",params![id,DOC,payload,hash,now.timestamp()])?;
        tx.execute(
            "INSERT INTO claim_annotations(assertion_id,source_label,forecast,cause_mismatch)
             VALUES(?1,'Briefing',?2,?3)",
            params![id, key == "outlook", mismatch],
        )?;
    }
    tx.commit()
}
