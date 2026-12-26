use std::path::PathBuf;

use nikti_lib::index::{database::Database, sample};

#[test]
#[ignore = "manual deterministic sample-workspace generator"]
fn generate_sample_data() {
    let root = std::env::var_os(nikti_lib::setting_name!("SAMPLE_DATA"))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .join("target")
                .join("sample-data")
        });
    std::fs::create_dir_all(&root).unwrap();
    let database = Database::open(&root.join("sample.sqlite")).unwrap();
    database
        .with_connection(|connection| sample::seed(connection))
        .unwrap();
    database
        .with_connection(|connection| {
            sample::seed_files(connection, &root).map_err(rusqlite::Error::InvalidParameterName)
        })
        .unwrap();

    let filings = root.join("sample").join("filings");
    let pdf_count = std::fs::read_dir(&filings)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "pdf")
        })
        .count();
    assert!(pdf_count >= 9);
    let workbook_count = std::fs::read_dir(root.join("sample").join("portfolio"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "xlsx")
        })
        .count();
    assert!(workbook_count >= 1);
    println!("sample workspace: {}", root.display());
}
