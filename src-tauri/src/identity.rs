//! The single local author of receipts and analyst decisions.
use crate::runtime::receipt::ReceiptActor;

pub const USER_ID: &str = "local-user";

pub fn local() -> ReceiptActor {
    ReceiptActor {
        user_id: USER_ID.into(),
        org_id: "local".into(),
    }
}
