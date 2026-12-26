//! Product strings shared by the shell, documents, network clients and development tools.
//! The literal macros also work inside static prompts, XML and match patterns.
macro_rules! product_name {
    () => {
        "Nikti"
    };
}
pub(crate) use product_name;

macro_rules! product_id {
    () => {
        "nikti"
    };
}
pub(crate) use product_id;

#[macro_export]
macro_rules! setting_name {
    ($suffix:literal) => {
        concat!("NIKTI_", $suffix)
    };
}

pub const NAME: &str = product_name!();
pub const ID: &str = product_id!();
pub const BUNDLE_ID: &str = concat!("com.tanziro.", product_id!());
pub const DATABASE: &str = concat!(product_id!(), ".sqlite");
pub const SAMPLE_DATABASE: &str = concat!(product_id!(), "-sample.sqlite");
pub const RECEIPT_MARKER: &str = "NIKTI_RECEIPT_V1";
pub const EVIDENCE_URL: &str = concat!(product_id!(), "://evidence");
pub const EGRESS_FILE: &str = concat!(product_id!(), "-egress.json");
pub const ALIASES_FILE: &str = concat!(product_id!(), "-aliases.json");
pub const LATEST_RELEASE: &str = concat!(
    "https://api.github.com/repos/tanzir71/", product_id!(), "/releases/latest"
);
pub const USER_AGENT: &str = concat!(
    product_name!(),
    "/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/tanzir71/",
    product_id!(),
    ")"
);

pub fn sample_workbook(version: impl std::fmt::Display) -> String {
    format!("{ID}-sample-portfolio-v{version}.xlsx")
}
