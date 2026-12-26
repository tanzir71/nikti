//! Unsigned content binding. The metadata digest travels inside the document;
//! changing only the sidecar cannot produce Match. This does not authenticate an issuer.
use super::{ReceiptError, VerificationReceipt, content_hash};

const MARKER: &str = crate::brand::RECEIPT_MARKER;
pub fn metadata_hash(receipt: &VerificationReceipt) -> Result<String, ReceiptError> {
    let mut value = serde_json::to_value(receipt)?;
    value
        .as_object_mut()
        .expect("receipt object")
        .remove("metadataHash");
    value["document"]
        .as_object_mut()
        .expect("document object")
        .remove("contentHash");
    Ok(content_hash(&serde_json::to_vec(&value)?))
}

fn prepare(receipt: &mut VerificationReceipt) -> Result<String, ReceiptError> {
    if receipt.metadata_hash.is_some() {
        return Err(ReceiptError::Binding(
            "Receipt has already been bound to a document".into(),
        ));
    }
    super::validate_minimal_disclosure(receipt)?;
    receipt.receipt_version = 2;
    let hash = metadata_hash(receipt)?;
    receipt.metadata_hash = Some(hash.clone());
    Ok(hash)
}

pub fn seal_pdf(
    receipt: &mut VerificationReceipt,
    document: &mut Vec<u8>,
) -> Result<(), ReceiptError> {
    if !document.starts_with(b"%PDF-") {
        return Err(ReceiptError::Binding(
            "Receipt PDF binding requires PDF bytes".into(),
        ));
    }
    let hash = prepare(receipt)?;
    // PDF permits comments following %%EOF. No document text or source material
    // is added to the sidecar; the PDF carries only the digest.
    document.extend_from_slice(format!("\n% {MARKER} {hash}\n").as_bytes());
    receipt.document.content_hash = content_hash(document);
    Ok(())
}

pub fn seal_json(
    receipt: &mut VerificationReceipt,
    document: &mut Vec<u8>,
) -> Result<(), ReceiptError> {
    let content: serde_json::Value = serde_json::from_slice(document)?;
    let hash = prepare(receipt)?;
    *document = serde_json::to_vec(
        &serde_json::json!({"receiptBinding":MARKER,"receiptMetadataHash":hash,"content":content}),
    )?;
    receipt.document.content_hash = content_hash(document);
    Ok(())
}

pub fn matches(receipt: &VerificationReceipt, document: &[u8]) -> bool {
    if receipt.receipt_version != 2 || super::validate_minimal_disclosure(receipt).is_err() {
        return false;
    }
    let Some(hash) = &receipt.metadata_hash else {
        return false;
    };
    if !metadata_hash(receipt).is_ok_and(|actual| &actual == hash) {
        return false;
    }
    if document.starts_with(b"%PDF-") {
        return document.ends_with(format!("\n% {MARKER} {hash}\n").as_bytes());
    }
    if document.len() > 32 * 1024 * 1024 {
        return false;
    }
    serde_json::from_slice::<serde_json::Value>(document).is_ok_and(|value| {
        value.get("receiptBinding").and_then(|v| v.as_str()) == Some(MARKER)
            && value.get("receiptMetadataHash").and_then(|v| v.as_str()) == Some(hash)
            && value.get("content").is_some()
    })
}

pub fn has_marker(document: &[u8]) -> bool {
    document
        .windows(MARKER.len())
        .any(|bytes| bytes == MARKER.as_bytes())
}
