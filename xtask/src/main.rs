#[allow(dead_code, unused_imports)]
#[path = "../../src-tauri/src/brand.rs"]
mod brand;
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};

const CONFIG_FILE: &str = ".env.desktop";

fn main() -> ExitCode {
    let root = match workspace_root() {
        Ok(root) => root,
        Err(error) => return fail(error),
    };
    if let Err(error) = load_environment(&root.join(CONFIG_FILE)) {
        return fail(error);
    }
    let command = env::args().nth(1).unwrap_or_else(|| "help".into());
    let result = match command.as_str() {
        "measure-voice" => run(&root, "cargo", [
            "run", "--release", "--manifest-path", "src-tauri/Cargo.toml", "--features", "voice",
            "--example", "measure_voice",
        ]),
        "tokens" => run(&root, "node", ["scripts/tokens.mjs"]),
        "dev" => run(&root, package_runner(), ["desktop:dev"]),
        "build" => run(&root, package_runner(), ["desktop:build"]),
        "test" => test(&root),
        "doctor" => doctor(&root),
        "reset-db" => reset_database(),
        "reindex" => request_reindex(),
        "gen-types" => run(&root, package_runner(), ["gen:types"]),
        "universe" => generate_universe(&root, &env::args().skip(2).collect::<Vec<_>>()),
        "eval" => evaluate(&root, &env::args().skip(2).collect::<Vec<_>>()),
        "doc-gallery" => document_gallery(&root),
        "sample-data" => sample_data(&root),
        "saudi-verify" => saudi_verify(&root),
        "saudi-record" => saudi_record(&root, &env::args().skip(2).collect::<Vec<_>>()),
        "discover-archive" => discover_archive(&root, &env::args().skip(2).collect::<Vec<_>>()),
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        other => Err(format!(
            "unknown task {other:?}; run `just --list` or `cargo xtask help`"
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(error),
    }
}

#[derive(Debug, Clone, Serialize)]
struct UniverseCompany {
    id: String,
    symbol: Option<String>,
    name_en: String,
    name_ar: Option<String>,
    sector: Option<String>,
    wikidata_qid: String,
    wiki_en: Option<String>,
    wiki_ar: Option<String>,
    news_query: String,
}

fn binding<'a>(row: &'a Value, key: &str) -> Option<&'a str> {
    row.get(key)?.get("value")?.as_str()
}

fn article_title(url: Option<&str>) -> Option<String> {
    let encoded = url?.rsplit('/').next()?.trim();
    (!encoded.is_empty()).then(|| {
        percent_decode_str(encoded)
            .decode_utf8_lossy()
            .replace('_', " ")
    })
}

fn generate_universe(root: &Path, arguments: &[String]) -> Result<(), String> {
    if !arguments.is_empty() {
        return Err("usage: cargo xtask universe".into());
    }
    const ENDPOINT: &str = "https://query.wikidata.org/sparql";
    const QUERY: &str = r#"
SELECT ?company ?companyLabel ?companyLabelAr ?ticker ?sectorLabel ?articleEn ?articleAr WHERE {
  ?company p:P414 ?exchangeStatement .
  ?exchangeStatement ps:P414 wd:Q2006583 .
  OPTIONAL { { ?company wdt:P249 ?ticker . } UNION { ?exchangeStatement pq:P249 ?ticker . } }
  OPTIONAL { ?company wdt:P452 ?sector . }
  OPTIONAL { ?company rdfs:label ?companyLabelAr FILTER(LANG(?companyLabelAr) = "ar") }
  OPTIONAL { ?articleEn schema:about ?company; schema:isPartOf <https://en.wikipedia.org/> . }
  OPTIONAL { ?articleAr schema:about ?company; schema:isPartOf <https://ar.wikipedia.org/> . }
  SERVICE wikibase:label { bd:serviceParam wikibase:language "en". }
}
ORDER BY STR(?company) STR(?ticker)
"#;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .user_agent(crate::brand::USER_AGENT)
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(ENDPOINT)
        .query(&[("query", QUERY), ("format", "json")])
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| format!("Wikidata universe query failed: {error}"))?;
    let payload: Value = response
        .json()
        .map_err(|error| format!("Wikidata universe response was invalid: {error}"))?;
    let rows = payload
        .pointer("/results/bindings")
        .and_then(Value::as_array)
        .ok_or_else(|| "Wikidata universe response had no bindings".to_owned())?;
    let mut companies = BTreeMap::<String, UniverseCompany>::new();
    for row in rows {
        let uri = binding(row, "company").ok_or("Wikidata company URI missing")?;
        let qid = uri
            .rsplit('/')
            .next()
            .filter(|value| {
                value.strip_prefix('Q').is_some_and(|digits| {
                    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
                })
            })
            .ok_or_else(|| format!("invalid Wikidata company URI {uri}"))?;
        let arabic_name = binding(row, "companyLabelAr").map(str::to_owned);
        let name = binding(row, "companyLabel")
            .filter(|value| *value != qid)
            .or(arabic_name.as_deref())
            .unwrap_or(qid)
            .trim()
            .to_owned();
        let item = companies
            .entry(qid.to_owned())
            .or_insert_with(|| UniverseCompany {
                id: format!("WIKIDATA:{qid}"),
                symbol: None,
                name_en: name.clone(),
                name_ar: arabic_name.clone(),
                sector: binding(row, "sectorLabel").map(str::to_owned),
                wikidata_qid: qid.into(),
                wiki_en: article_title(binding(row, "articleEn")),
                wiki_ar: article_title(binding(row, "articleAr")),
                news_query: name,
            });
        if item.symbol.is_none() {
            item.symbol = binding(row, "ticker").map(str::to_owned);
        }
        if item.name_ar.is_none() {
            item.name_ar = binding(row, "companyLabelAr").map(str::to_owned);
        }
        if item.sector.is_none() {
            item.sector = binding(row, "sectorLabel").map(str::to_owned);
        }
        if item.wiki_en.is_none() {
            item.wiki_en = article_title(binding(row, "articleEn"));
        }
        if item.wiki_ar.is_none() {
            item.wiki_ar = article_title(binding(row, "articleAr"));
        }
    }
    if companies.len() < 25 {
        return Err(format!(
            "Wikidata returned only {} Tadawul issuers; refusing to replace the snapshot",
            companies.len()
        ));
    }
    let company_count = companies.len();
    let path = root.join("src-tauri/assets/universe/tadawul.json");
    let parent = path
        .parent()
        .ok_or_else(|| "universe snapshot path has no parent".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    let bytes = serde_json::to_vec_pretty(&companies.into_values().collect::<Vec<_>>())
        .map_err(|error| error.to_string())?;
    fs::write(&path, bytes)
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    println!(
        "wrote {company_count} Tadawul issuers to {}",
        path.display()
    );
    Ok(())
}

fn workspace_root() -> Result<PathBuf, String> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "xtask must be located under the workspace root".into())
}

fn package_runner() -> &'static str {
    if cfg!(windows) { "pnpm.cmd" } else { "pnpm" }
}

fn test(root: &Path) -> Result<(), String> {
    run(root, package_runner(), ["test"])?;
    run(
        root,
        "cargo",
        ["test", "--manifest-path", "src-tauri/Cargo.toml"],
    )
}

fn doctor(root: &Path) -> Result<(), String> {
    println!(concat!(crate::brand::product_name!(), " doctor\n"));
    let mut missing = Vec::new();
    for (label, program, arguments) in [
        ("Node.js", "node", vec!["--version"]),
        ("pnpm", package_runner(), vec!["--version"]),
        ("Rust", "rustc", vec!["--version"]),
        ("Cargo", "cargo", vec!["--version"]),
    ] {
        match output(root, program, arguments) {
            Ok(version) => println!("  ok  {label:<18} {}", version.trim()),
            Err(error) => {
                println!("  !!  {label:<18} {error}");
                missing.push(label);
            }
        }
    }

    if cfg!(target_os = "linux") {
        let result = run_quiet(
            root,
            "pkg-config",
            [
                "--exists",
                "webkit2gtk-4.1",
                "javascriptcoregtk-4.1",
                "libsoup-3.0",
            ],
        );
        report_platform_dependency(
            "WebKitGTK 4.1 + libsoup 3",
            result,
            "install the Tauri Linux prerequisites listed in README.md",
            &mut missing,
        );
    } else if cfg!(target_os = "macos") {
        let result = run_quiet(root, "xcode-select", ["-p"]);
        report_platform_dependency(
            "Xcode command-line tools",
            result,
            "run `xcode-select --install`",
            &mut missing,
        );
    } else if cfg!(windows) {
        let result = Command::new("reg.exe")
            .args([
                "query",
                r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients",
                "/s",
                "/f",
                "WebView2 Runtime",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|error| error.to_string())
            .and_then(|status| {
                status
                    .success()
                    .then_some(())
                    .ok_or_else(|| "not detected".into())
            });
        report_platform_dependency(
            "Microsoft WebView2 runtime",
            result,
            "install the Evergreen WebView2 Runtime",
            &mut missing,
        );
    }

    println!("\nConfiguration ({CONFIG_FILE})");
    let llm_base =
        env::var(crate::setting_name!("LLM_BASE_URL")).is_ok_and(|value| !value.trim().is_empty());
    let llm_model =
        env::var(crate::setting_name!("LLM_MODEL")).is_ok_and(|value| !value.trim().is_empty());
    match (llm_base, llm_model) {
        (false, false) => {
            println!("  --  local inference (optional; deterministic features remain available)")
        }
        (true, true) => println!("  ok  inference endpoint and model configured"),
        _ => {
            println!(
                "  !!  inference requires both {} and {}",
                crate::setting_name!("LLM_BASE_URL"),
                crate::setting_name!("LLM_MODEL")
            );
            missing.push("complete inference configuration");
        }
    }

    if !root.join("node_modules").is_dir() {
        missing.push("workspace dependencies");
        println!("\n  !!  node_modules is absent; run `pnpm install --frozen-lockfile`");
    }
    if missing.is_empty() {
        println!(concat!(
            "\nDoctor passed. This machine can build ",
            crate::brand::product_name!(),
            "."
        ));
        Ok(())
    } else {
        Err(format!(
            "doctor found {} missing prerequisite(s)",
            missing.len()
        ))
    }
}

fn report_platform_dependency(
    label: &'static str,
    result: Result<(), String>,
    remediation: &str,
    missing: &mut Vec<&'static str>,
) {
    match result {
        Ok(()) => println!("  ok  {label}"),
        Err(_) => {
            println!("  !!  {label:<18} {remediation}");
            missing.push(label);
        }
    }
}

fn reset_database() -> Result<(), String> {
    let directory = app_data_dir()?;
    let mut removed = 0;
    for name in [
        crate::brand::DATABASE,
        concat!(crate::brand::product_id!(), ".sqlite-wal"),
        concat!(crate::brand::product_id!(), ".sqlite-shm"),
    ] {
        let path = directory.join(name);
        if path.is_file() {
            fs::remove_file(&path)
                .map_err(|error| format!("could not remove {}: {error}", path.display()))?;
            println!("removed {}", path.display());
            removed += 1;
        }
    }
    let artifacts = directory.join("artifacts");
    if artifacts.is_dir() {
        fs::remove_dir_all(&artifacts)
            .map_err(|error| format!("could not remove {}: {error}", artifacts.display()))?;
        println!("removed {}", artifacts.display());
        removed += 1;
    }
    if removed == 0 {
        println!("no desktop database exists at {}", directory.display());
    } else {
        println!(
            "database reset complete; local threads, index, and run history are not recoverable"
        );
    }
    Ok(())
}

fn request_reindex() -> Result<(), String> {
    let directory = app_data_dir()?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("could not create {}: {error}", directory.display()))?;
    let marker = directory.join("reindex.request");
    fs::write(&marker, b"reindex-v1\n")
        .map_err(|error| format!("could not write {}: {error}", marker.display()))?;
    println!(
        "reindex requested at {}; the desktop will rebuild local search data on next launch",
        marker.display()
    );
    Ok(())
}

fn evaluate(root: &Path, arguments: &[String]) -> Result<(), String> {
    if arguments == ["never-stuck"] {
        return evaluate_never_stuck(root);
    }
    eval_model_argument(arguments).and_then(|model| evaluate_harness(root, model))
}

fn evaluate_never_stuck(root: &Path) -> Result<(), String> {
    let status = Command::new("cargo")
        .current_dir(root)
        .args([
            "test",
            "--manifest-path",
            "src-tauri/Cargo.toml",
            "--test",
            "harness",
            "never_stuck",
            "--",
            "--nocapture",
        ])
        .status()
        .map_err(|error| format!("could not start never-stuck evaluator: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("never-stuck evaluator exited with {status}"))
    }
}

fn document_gallery(root: &Path) -> Result<(), String> {
    let output = root.join("target").join("doc-gallery");
    let status = Command::new("cargo")
        .current_dir(root)
        .env(crate::setting_name!("DOC_GALLERY"), &output)
        .args([
            "test",
            "--manifest-path",
            "src-tauri/Cargo.toml",
            "--test",
            "doc_gallery",
            "build_doc_gallery",
            "--",
            "--ignored",
            "--nocapture",
        ])
        .status()
        .map_err(|error| format!("could not start document gallery generator: {error}"))?;
    if status.success() {
        println!("open {}", output.join("index.html").display());
        Ok(())
    } else {
        Err(format!("document gallery generator exited with {status}"))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SampleFixture {
    companies: Vec<SampleCompany>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SampleCompany {
    name: String,
    name_ar: String,
}

fn sample_data(root: &Path) -> Result<(), String> {
    let fixture_path = root.join("src-tauri").join("sample").join("workspace.json");
    let fixture: SampleFixture = serde_json::from_slice(
        &fs::read(&fixture_path)
            .map_err(|error| format!("could not read {}: {error}", fixture_path.display()))?,
    )
    .map_err(|error| format!("invalid sample fixture: {error}"))?;
    validate_sample_names(root, &fixture.companies)?;

    let output = root.join("target").join("sample-data");
    let status = Command::new("cargo")
        .current_dir(root)
        .env(crate::setting_name!("SAMPLE_DATA"), &output)
        .args([
            "test",
            "--manifest-path",
            "src-tauri/Cargo.toml",
            "--test",
            "sample_data",
            "generate_sample_data",
            "--",
            "--ignored",
            "--nocapture",
        ])
        .status()
        .map_err(|error| format!("could not start sample-data generator: {error}"))?;
    if status.success() {
        println!(
            "generated deterministic sample workspace in {}",
            output.display()
        );
        Ok(())
    } else {
        Err(format!("sample-data generator exited with {status}"))
    }
}

fn validate_sample_names(root: &Path, companies: &[SampleCompany]) -> Result<(), String> {
    let universe_path = root
        .join("src-tauri")
        .join("assets")
        .join("universe")
        .join("tadawul.json");
    let universe: Vec<Value> = serde_json::from_slice(
        &fs::read(&universe_path)
            .map_err(|error| format!("could not read {}: {error}", universe_path.display()))?,
    )
    .map_err(|error| format!("invalid bundled universe: {error}"))?;
    let universe_names = universe
        .iter()
        .flat_map(|company| [company.get("name_en"), company.get("name_ar")])
        .flatten()
        .filter_map(Value::as_str)
        .map(normalize_legal_name)
        .collect::<BTreeSet<_>>();
    // Sample generation is an offline build task. Check the same local snapshots
    // on every machine and never send the sample file's contents to a service.
    let mut legal_names = BTreeSet::new();
    for fixture in [
        "gleif-lei.json",
        "gleif-children-page1.json",
        "gleif-children-page2.json",
        "gleif-children-page3.json",
        "gleif-children-page4.json",
    ] {
        let path = root.join("src-tauri/fixtures/public").join(fixture);
        let snapshot: Value = serde_json::from_slice(
            &fs::read(&path)
                .map_err(|error| format!("could not read {}: {error}", path.display()))?,
        )
        .map_err(|error| format!("invalid public snapshot {fixture}: {error}"))?;
        let records = match &snapshot["data"] {
            Value::Array(items) => items.as_slice(),
            item => std::slice::from_ref(item),
        };
        for record in records {
            let name = record
                .pointer("/attributes/entity/legalName/name")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("missing legal name in {fixture}"))?;
            legal_names.insert(normalize_legal_name(name));
        }
    }
    let mut seen = BTreeSet::new();
    for company in companies {
        for name in [&company.name, &company.name_ar] {
            let normalized = normalize_legal_name(name);
            if normalized.is_empty() || !seen.insert(normalized.clone()) {
                return Err(format!("missing or duplicate sample name: {name}"));
            }
            if universe_names.contains(&normalized) || legal_names.contains(&normalized) {
                return Err(format!(
                    "sample company name matches a bundled public record: {name}"
                ));
            }
        }
    }
    println!("Checked sample names against bundled Tadawul and GLEIF records offline.");
    Ok(())
}

fn normalize_legal_name(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn evaluate_harness(root: &Path, model: Option<String>) -> Result<(), String> {
    let model = model.filter(|value| !value.trim().is_empty());
    let context_status = Command::new("cargo")
        .current_dir(root)
        .args([
            "test",
            "--manifest-path",
            "src-tauri/Cargo.toml",
            "--test",
            "context_conversations",
        ])
        .status()
        .map_err(|error| format!("could not start context conversation evaluator: {error}"))?;
    if !context_status.success() {
        return Err(format!(
            "context conversation evaluator exited with {context_status}"
        ));
    }
    let mut command = Command::new("cargo");
    command.current_dir(root).args([
        "test",
        "--manifest-path",
        "src-tauri/Cargo.toml",
        "--test",
        "harness",
    ]);
    if let Some(model) = model {
        command.env(crate::setting_name!("LLM_MODEL"), model);
    }
    command.env(crate::setting_name!("EVAL_RUNS"), "5").args([
        "live_grounding_eval",
        "--",
        "--ignored",
        "--nocapture",
    ]);
    let status = command
        .status()
        .map_err(|error| format!("could not start evaluation harness: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("evaluation harness exited with {status}"))
    }
}

fn eval_model_argument(arguments: &[String]) -> Result<Option<String>, String> {
    let Some(first) = arguments.first() else {
        return Ok(None);
    };
    if first == "--model" {
        let model = arguments
            .get(1)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| "--model requires an exact model identifier".to_owned())?;
        if arguments.len() != 2 {
            return Err("eval accepts only one --model value".into());
        }
        return Ok(Some(model.clone()));
    }
    if arguments.len() != 1 {
        return Err("eval accepts either no argument or one model identifier".into());
    }
    Ok(Some(first.clone()))
}

fn app_data_dir() -> Result<PathBuf, String> {
    if cfg!(windows) {
        env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|path| path.join(crate::brand::BUNDLE_ID))
            .ok_or_else(|| "APPDATA is not available".into())
    } else if cfg!(target_os = "macos") {
        env::var_os("HOME")
            .map(PathBuf::from)
            .map(|path| {
                path.join("Library/Application Support")
                    .join(crate::brand::BUNDLE_ID)
            })
            .ok_or_else(|| "the user home directory is not available".into())
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|path| path.join(".local/share"))
            })
            .map(|path| path.join(crate::brand::BUNDLE_ID))
            .ok_or_else(|| "neither XDG_DATA_HOME nor the user home directory is available".into())
    }
}

fn load_environment(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Ok(());
    }
    let contents = fs::read_to_string(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    for (line_number, raw) in contents.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("{}:{} is not KEY=VALUE", path.display(), line_number + 1))?;
        let key = key.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|character| character == '_' || character.is_ascii_alphanumeric())
        {
            return Err(format!(
                "{}:{} has an invalid variable name",
                path.display(),
                line_number + 1
            ));
        }
        if env::var_os(key).is_none() {
            // SAFETY: xtask loads configuration before starting worker threads or child processes.
            unsafe { env::set_var(key, unquote(value.trim())) };
        }
    }
    Ok(())
}

fn unquote(value: &str) -> &str {
    if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

fn run<I, S>(root: &Path, program: &str, arguments: I) -> Result<(), String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let status = Command::new(program)
        .args(arguments)
        .current_dir(root)
        .status()
        .map_err(|error| format!("could not run {program}: {error}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("{program} exited with {status}"))
}

fn run_quiet<I, S>(root: &Path, program: &str, arguments: I) -> Result<(), String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let status = Command::new(program)
        .args(arguments)
        .current_dir(root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("could not run {program}: {error}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("{program} exited with {status}"))
}

fn output<I, S>(root: &Path, program: &str, arguments: I) -> Result<String, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let output = Command::new(program)
        .args(arguments)
        .current_dir(root)
        .output()
        .map_err(|error| format!("not found ({error})"))?;
    if !output.status.success() {
        return Err(format!("exited with {}", output.status));
    }
    String::from_utf8(output.stdout).map_err(|error| error.to_string())
}

fn print_help() {
    println!(
        "{} tasks:\n\
         \n  dev        start Vite and the Tauri application\
         \n  build      create the native desktop bundle\
         \n  test       run desktop and Rust tests\
         \n  doctor     verify cross-platform prerequisites and configuration\
         \n  reset-db   permanently delete this device's local desktop database\
         \n  reindex    request a local search rebuild on next launch\
         \n  gen-types  regenerate TypeScript contracts from Rust\
         \n  universe   regenerate the bundled Tadawul universe from Wikidata\
         \n  eval [--model <name>]  run five live endpoint trials per grounding case\
         \n  eval never-stuck  run the offline breadth-first follow-up acceptance walk\
         \n  doc-gallery  render every document template and an HTML contact sheet\
         \n  measure-voice  measure local CPU speech recognition on a synthetic clip\
         \n  sample-data  validate fictional names and generate the sample workspace files\
         \n  saudi-verify  verify Saudi manifest paths remain allowed by robots.txt\
         \n  saudi-record [--geo]  refresh the bounded Saudi parser fixtures; --geo records ODP fixtures from KSA\
         \n  discover-archive <registered-host>  list Internet Archive captures and save JS bundles under target/discovery only",
        crate::brand::NAME
    );
}

fn saudi_manifest(root: &Path, name: &str) -> Result<Value, String> {
    let path = root
        .join("src-tauri/src/opendata/manifests/saudi")
        .join(name);
    let bytes =
        fs::read(&path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("invalid {}: {error}", path.display()))
}

fn saudi_manifest_urls(root: &Path) -> Result<Vec<(String, Vec<reqwest::Url>)>, String> {
    let nsdp = saudi_manifest(root, "nsdp.json")?;
    let nsdp_base = nsdp
        .get("baseUrl")
        .and_then(Value::as_str)
        .ok_or("NSDP baseUrl is missing")?;
    let nsdp_base = reqwest::Url::parse(nsdp_base).map_err(|error| error.to_string())?;
    let nsdp_urls = nsdp
        .get("files")
        .and_then(Value::as_array)
        .ok_or("NSDP files are missing")?
        .iter()
        .map(|file| {
            let name = file
                .get("name")
                .and_then(Value::as_str)
                .ok_or("NSDP file name is missing")?;
            let mut url = nsdp_base.clone();
            url.path_segments_mut()
                .map_err(|_| "NSDP base URL cannot be extended")?
                .push(name);
            Ok(url)
        })
        .collect::<Result<Vec<_>, String>>()?;

    let data = saudi_manifest(root, "datasaudi.json")?;
    let data_base = data
        .get("baseUrl")
        .and_then(Value::as_str)
        .ok_or("DataSaudi baseUrl is missing")?;
    let data_base = reqwest::Url::parse(data_base).map_err(|error| error.to_string())?;
    let data_urls = data
        .get("queries")
        .and_then(Value::as_array)
        .ok_or("DataSaudi queries are missing")?
        .iter()
        .map(|query| {
            let cube = query
                .get("cube")
                .and_then(Value::as_str)
                .ok_or("DataSaudi cube is missing")?;
            let drilldowns = query
                .get("drilldowns")
                .and_then(Value::as_array)
                .ok_or("DataSaudi drilldowns are missing")?
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(",");
            let measures = query
                .get("measures")
                .and_then(Value::as_array)
                .ok_or("DataSaudi measures are missing")?
                .iter()
                .filter_map(|measure| measure.get("name").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(",");
            let period = query
                .get("periodColumn")
                .and_then(Value::as_str)
                .ok_or("DataSaudi periodColumn is missing")?;
            let limit = query
                .get("limit")
                .and_then(Value::as_u64)
                .ok_or("DataSaudi limit is missing")?;
            let mut url = data_base
                .join("data.jsonrecords")
                .map_err(|error| error.to_string())?;
            url.query_pairs_mut()
                .append_pair("cube", cube)
                .append_pair("drilldowns", &drilldowns)
                .append_pair("measures", &measures)
                .append_pair("sort", &format!("{period}.desc"))
                .append_pair("limit", &limit.to_string())
                .append_pair("locale", "en");
            Ok(url)
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(vec![
        ("nsdp_sdmx".into(), nsdp_urls),
        ("datasaudi".into(), data_urls),
    ])
}

fn saudi_verification_urls(root: &Path) -> Result<Vec<(String, Vec<reqwest::Url>)>, String> {
    let mut grouped = BTreeMap::<String, Vec<reqwest::Url>>::new();
    for (source, urls) in saudi_manifest_urls(root)? {
        grouped.insert(source, urls);
    }
    let mut add = |source: &str, raw: &str| -> Result<(), String> {
        let url = reqwest::Url::parse(raw).map_err(|error| error.to_string())?;
        let host = url.host_str().ok_or_else(|| format!("{raw} has no host"))?;
        grouped
            .entry(format!("{source}@{host}"))
            .or_default()
            .push(url);
        Ok(())
    };

    let cma = saudi_manifest(root, "cma_opendata.json")?;
    if cma.get("importOnly").and_then(Value::as_bool) != Some(true) {
        add(
            "cma_open_data",
            cma.get("listingUrl")
                .and_then(Value::as_str)
                .ok_or("CMA listingUrl is missing")?,
        )?;
    }
    let registers = saudi_manifest(root, "registers.json")?;
    for register in registers
        .get("registries")
        .and_then(Value::as_array)
        .ok_or("register manifest entries are missing")?
        .iter()
        .filter(|register| register.get("importOnly").and_then(Value::as_bool) != Some(true))
    {
        add(
            "saudi_registers",
            register
                .get("url")
                .and_then(Value::as_str)
                .ok_or("register URL is missing")?,
        )?;
    }
    let documents = saudi_manifest(root, "documents.json")?;
    for listing in documents
        .get("listings")
        .and_then(Value::as_array)
        .ok_or("document listing URLs are missing")?
    {
        add(
            "saudi_documents",
            listing.as_str().ok_or("document listing URL is invalid")?,
        )?;
    }
    for document in documents
        .get("pinned")
        .and_then(Value::as_array)
        .ok_or("pinned documents are missing")?
        .iter()
        .filter(|document| document.get("importOnly").and_then(Value::as_bool) != Some(true))
    {
        add(
            "saudi_documents",
            document
                .get("url")
                .and_then(Value::as_str)
                .ok_or("pinned document URL is missing")?,
        )?;
    }
    Ok(grouped.into_iter().collect())
}

fn saudi_http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .user_agent(crate::brand::USER_AGENT)
        .build()
        .map_err(|error| error.to_string())
}

fn saudi_verify(root: &Path) -> Result<(), String> {
    let client = saudi_http_client()?;
    for (source, urls) in saudi_verification_urls(root)? {
        let first = urls
            .first()
            .ok_or_else(|| format!("{source} manifest has no paths"))?;
        let mut robots_url = first.clone();
        robots_url.set_path("/robots.txt");
        robots_url.set_query(None);
        let response = client
            .get(robots_url.clone())
            .send()
            .map_err(|error| format!("{source} robots.txt could not be checked: {error}"))?;
        let robots = if response.status() == reqwest::StatusCode::NOT_FOUND {
            String::new()
        } else {
            response
                .error_for_status()
                .map_err(|error| format!("{source} robots.txt could not be checked: {error}"))?
                .text()
                .map_err(|error| error.to_string())?
        };
        for url in &urls {
            if !robots_path_allowed(&robots, url.path()) {
                return Err(format!(
                    "{source} manifest path {} is disallowed by {robots_url}",
                    url.path()
                ));
            }
        }
        println!(
            "{source}: {} manifest paths allowed by robots.txt",
            urls.len()
        );
    }
    let audit = register_audit(root, &client)?;
    print_register_audit(&audit);
    if audit
        .iter()
        .any(|row| row.robots == "changed — review required")
    {
        return Err(
            "one or more Saudi source robots.txt files changed; review target/saudi-verify.json"
                .into(),
        );
    }
    Ok(())
}

fn saudi_record(root: &Path, arguments: &[String]) -> Result<(), String> {
    let geo = match arguments {
        [] => false,
        [flag] if flag == "--geo" => true,
        _ => return Err("usage: cargo xtask saudi-record [--geo]".into()),
    };
    saudi_verify(root)?;
    let client = saudi_http_client()?;
    if geo {
        return record_geo_fixtures(root, &client);
    }
    let fixture_root = root.join("src-tauri/fixtures/saudi");
    for (source, urls) in saudi_manifest_urls(root)? {
        let output = fixture_root.join(&source);
        fs::create_dir_all(&output).map_err(|error| error.to_string())?;
        for (index, url) in urls.iter().enumerate() {
            let response = client
                .get(url.clone())
                .send()
                .and_then(reqwest::blocking::Response::error_for_status)
                .map_err(|error| format!("could not record {url}: {error}"))?;
            let bytes = response.bytes().map_err(|error| error.to_string())?;
            if bytes.len() > 10 * 1024 * 1024 {
                return Err(format!("fixture from {url} exceeded 10 MB"));
            }
            let name = if source == "nsdp_sdmx" {
                url.path_segments()
                    .and_then(Iterator::last)
                    .unwrap_or("snapshot.xml")
                    .to_owned()
            } else {
                format!("query-{index:02}.json")
            };
            fs::write(output.join(name), &bytes).map_err(|error| error.to_string())?;
        }
        println!("{source}: recorded {} fixtures", urls.len());
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
struct CoverageRegisterEntry {
    id: String,
    hosts: Vec<String>,
    routes: Vec<CoverageRegisterRoute>,
    observed: CoverageObserved,
}

#[derive(Debug, Clone, Deserialize)]
struct CoverageRegisterRoute {
    url: String,
}

#[derive(Debug, Clone, Deserialize)]
struct CoverageObserved {
    state: String,
}

fn coverage_register(root: &Path) -> Result<Vec<CoverageRegisterEntry>, String> {
    let path = root.join("src-tauri/src/coverage/register.json");
    let bytes =
        fs::read(&path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("invalid {}: {error}", path.display()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegisterAuditRow {
    source: String,
    host: String,
    expected_state: String,
    observed_state: String,
    robots: String,
    robots_sha256: Option<String>,
    evidence: String,
}

fn register_audit(
    root: &Path,
    client: &reqwest::blocking::Client,
) -> Result<Vec<RegisterAuditRow>, String> {
    let entries = coverage_register(root)?;
    let previous_path = root.join("target/saudi-verify.json");
    let previous = fs::read(&previous_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<RegisterAuditRow>>(&bytes).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|row| (row.host.clone(), row))
        .collect::<BTreeMap<_, _>>();
    let mut targets = Vec::new();
    for entry in entries {
        for host in entry.hosts {
            let routes = entry
                .routes
                .iter()
                .filter_map(|route| reqwest::Url::parse(&route.url).ok())
                .filter(|url| url.host_str() == Some(host.as_str()))
                .map(|url| url.path().to_owned())
                .collect::<Vec<_>>();
            targets.push((entry.id.clone(), host, entry.observed.state.clone(), routes));
        }
    }
    targets.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
    targets.dedup_by(|left, right| left.1 == right.1);
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        for (source, host, expected_state, routes) in targets {
            let sender = sender.clone();
            let client = client.clone();
            let prior = previous.get(&host).cloned();
            scope.spawn(move || {
                let row = audit_host(
                    &client,
                    source,
                    host,
                    expected_state,
                    &routes,
                    prior.as_ref(),
                );
                let _ = sender.send(row);
            });
        }
    });
    drop(sender);
    let mut rows = receiver.into_iter().collect::<Vec<_>>();
    rows.sort_by(|left, right| left.host.cmp(&right.host));
    let parent = previous_path
        .parent()
        .ok_or("Saudi verification path has no parent")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    fs::write(
        &previous_path,
        serde_json::to_vec_pretty(&rows).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    Ok(rows)
}

fn audit_host(
    client: &reqwest::blocking::Client,
    source: String,
    host: String,
    expected_state: String,
    route_paths: &[String],
    previous: Option<&RegisterAuditRow>,
) -> RegisterAuditRow {
    let url = format!("https://{host}/robots.txt");
    match client.get(&url).send() {
        Ok(response) => {
            let status = response.status();
            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                return audit_failure(source, host, expected_state, "rate_limited", "HTTP 429");
            }
            if status == reqwest::StatusCode::FORBIDDEN {
                return audit_failure(
                    source,
                    host,
                    expected_state,
                    "waf_403",
                    "robots.txt returned HTTP 403",
                );
            }
            if status == reqwest::StatusCode::NOT_FOUND {
                return RegisterAuditRow {
                    source,
                    host,
                    expected_state,
                    observed_state: "reachable".into(),
                    robots: "unchanged (no robots.txt)".into(),
                    robots_sha256: None,
                    evidence: "robots.txt returned HTTP 404".into(),
                };
            }
            match response
                .error_for_status()
                .and_then(reqwest::blocking::Response::text)
            {
                Ok(body) => {
                    let digest = hex_digest(body.as_bytes());
                    let changed = previous
                        .and_then(|row| row.robots_sha256.as_deref())
                        .is_some_and(|old| old != digest);
                    let disallowed = route_paths
                        .iter()
                        .filter(|path| !robots_path_allowed(&body, path))
                        .cloned()
                        .collect::<Vec<_>>();
                    RegisterAuditRow {
                        source,
                        host,
                        expected_state,
                        observed_state: if disallowed.is_empty() {
                            "reachable"
                        } else {
                            "robots_blocked"
                        }
                        .into(),
                        robots: if changed {
                            "changed — review required"
                        } else if previous.is_some() {
                            "unchanged"
                        } else {
                            "first check"
                        }
                        .into(),
                        robots_sha256: Some(digest),
                        evidence: if disallowed.is_empty() {
                            format!(
                                "robots.txt checked; {} registered route(s) allowed",
                                route_paths.len()
                            )
                        } else {
                            format!("disallowed registered route(s): {}", disallowed.join(", "))
                        },
                    }
                }
                Err(error) => audit_failure(
                    source,
                    host,
                    expected_state,
                    "unreachable",
                    &error.to_string(),
                ),
            }
        }
        Err(error) => {
            let state = if error.is_timeout() {
                "timeout"
            } else if error.is_connect() {
                "connect_fail"
            } else {
                "unreachable"
            };
            audit_failure(source, host, expected_state, state, &error.to_string())
        }
    }
}

fn audit_failure(
    source: String,
    host: String,
    expected_state: String,
    observed_state: &str,
    evidence: &str,
) -> RegisterAuditRow {
    RegisterAuditRow {
        source,
        host,
        expected_state,
        observed_state: observed_state.into(),
        robots: "unavailable".into(),
        robots_sha256: None,
        evidence: evidence.chars().take(180).collect(),
    }
}

fn hex_digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn print_register_audit(rows: &[RegisterAuditRow]) {
    println!("| Source | Host | Registered state | Observed now | robots.txt | Evidence |");
    println!("|---|---|---|---|---|---|");
    for row in rows {
        println!(
            "| {} | {} | {} | {} | {} | {} |",
            row.source,
            row.host,
            row.expected_state,
            row.observed_state,
            row.robots,
            row.evidence.replace('|', "\\|").replace(['\r', '\n'], " ")
        );
    }
}

fn record_geo_fixtures(root: &Path, client: &reqwest::blocking::Client) -> Result<(), String> {
    let mut captures = vec![
        ("odp-landing", "https://open.data.gov.sa/api/landing-page/all-data".to_owned()),
        ("odp-catalogue-page-1", "https://open.data.gov.sa/api/dataset/search?page=1&size=100".to_owned()),
        ("odp-publishers", "https://open.data.gov.sa/api/publishers".to_owned()),
        ("odp-sample-metadata", "https://open.data.gov.sa/data/api/datasets?version=1&dataset=a5bd7e7b-a2d4-4644-8772-44be5eb8631f".to_owned()),
    ];
    for (label, variable) in [
        ("moj-resource", crate::setting_name!("GEO_MOJ_RESOURCE")),
        ("hrsd-resource", crate::setting_name!("GEO_HRSD_RESOURCE")),
        ("gosi-resource", crate::setting_name!("GEO_GOSI_RESOURCE")),
    ] {
        let url = env::var(variable).map_err(|_| {
            format!("{variable} must contain the direct official sample-resource URL when recording --geo")
        })?;
        let parsed =
            reqwest::Url::parse(&url).map_err(|error| format!("invalid {variable}: {error}"))?;
        if parsed.scheme() != "https"
            || !parsed
                .host_str()
                .is_some_and(|host| host.ends_with(".gov.sa") || host == "open.data.gov.sa")
        {
            return Err(format!(
                "{variable} must be an official Saudi government HTTPS URL"
            ));
        }
        captures.push((label, url));
    }
    let output = root.join("src-tauri/fixtures/coverage/geo");
    fs::create_dir_all(&output).map_err(|error| error.to_string())?;
    let mut manifest = Vec::new();
    for (label, raw_url) in captures {
        let url = reqwest::Url::parse(&raw_url).map_err(|error| error.to_string())?;
        let response = client
            .get(url.clone())
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|error| format!("could not record {url}: {error}"))?;
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("application/octet-stream")
            .to_owned();
        let bytes = response.bytes().map_err(|error| error.to_string())?;
        if bytes.is_empty() || bytes.len() > 50 * 1024 * 1024 {
            return Err(format!("geo fixture {label} was empty or exceeded 50 MB"));
        }
        let extension = if content_type.contains("json") {
            "json"
        } else if content_type.contains("csv") {
            "csv"
        } else if content_type.contains("spreadsheet") {
            "xlsx"
        } else {
            "bin"
        };
        let file_name = format!("{label}.{extension}");
        fs::write(output.join(&file_name), &bytes).map_err(|error| error.to_string())?;
        manifest.push(serde_json::json!({
            "label": label,
            "url": url.to_string(),
            "file": file_name,
            "contentType": content_type,
            "sha256": hex_digest(&bytes),
            "recordedAt": chrono_like_timestamp(),
            "archiveShapeOnly": false
        }));
    }
    fs::write(
        output.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    println!(
        "geo: recorded {} fixtures to {}",
        manifest.len(),
        output.display()
    );
    Ok(())
}

fn chrono_like_timestamp() -> String {
    // A portable UTC-ish audit stamp without adding a time dependency to xtask.
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs().to_string())
        .unwrap_or_else(|_| "0".into())
}

fn discover_archive(root: &Path, arguments: &[String]) -> Result<(), String> {
    let [requested] = arguments else {
        return Err("usage: cargo xtask discover-archive <registered-host>".into());
    };
    let host = requested
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    if host.contains(['/', '?', '#', '@']) || host.is_empty() {
        return Err("discover-archive accepts one host name, not a URL path".into());
    }
    let registered = coverage_register(root)?
        .into_iter()
        .flat_map(|entry| entry.hosts)
        .any(|candidate| candidate.eq_ignore_ascii_case(host));
    if !registered {
        return Err(format!(
            "{host} is not an exact host in the shipped Saudi source register"
        ));
    }
    let client = saudi_http_client()?;
    let response: Value = client
        .get("https://web.archive.org/cdx/search/cdx")
        .query(&[
            ("url", format!("{host}/*")),
            ("output", "json".into()),
            ("fl", "timestamp,original,mimetype,statuscode,digest".into()),
            ("filter", "statuscode:200".into()),
            ("collapse", "digest".into()),
            ("limit", "5000".into()),
        ])
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| format!("Internet Archive CDX query failed: {error}"))?
        .json()
        .map_err(|error| format!("Internet Archive CDX response was invalid: {error}"))?;
    let rows = response
        .as_array()
        .ok_or("Internet Archive CDX response was not tabular")?;
    let output = root.join("target/discovery").join(
        host.chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() {
                    character
                } else {
                    '-'
                }
            })
            .collect::<String>(),
    );
    fs::create_dir_all(&output).map_err(|error| error.to_string())?;
    fs::write(
        output.join("captures.json"),
        serde_json::to_vec_pretty(&response).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let mut downloaded = 0usize;
    for row in rows.iter().skip(1).filter_map(Value::as_array) {
        let timestamp = row.first().and_then(Value::as_str).unwrap_or_default();
        let original = row.get(1).and_then(Value::as_str).unwrap_or_default();
        let mime = row.get(2).and_then(Value::as_str).unwrap_or_default();
        if timestamp.is_empty()
            || original.is_empty()
            || !(mime.contains("javascript")
                || original
                    .split('?')
                    .next()
                    .is_some_and(|path| path.ends_with(".js")))
            || downloaded >= 40
        {
            continue;
        }
        let archive_url = format!("https://web.archive.org/web/{timestamp}id_/{original}");
        let bytes = match client
            .get(&archive_url)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .and_then(reqwest::blocking::Response::bytes)
        {
            Ok(bytes) if !bytes.is_empty() && bytes.len() <= 5 * 1024 * 1024 => bytes,
            _ => continue,
        };
        let name = format!(
            "{downloaded:03}-{timestamp}-{}.js",
            &hex_digest(original.as_bytes())[..16]
        );
        fs::write(output.join(name), bytes).map_err(|error| error.to_string())?;
        downloaded += 1;
    }
    println!(
        "archive discovery: {} captures listed, {downloaded} JavaScript bundles saved to {} (developer discovery only; never compiled)",
        rows.len().saturating_sub(1),
        output.display()
    );
    Ok(())
}

#[derive(Debug)]
struct RobotsRule {
    allow: bool,
    pattern: String,
}

fn robots_path_allowed(body: &str, path: &str) -> bool {
    let groups = robots_groups(body);
    let named = groups
        .iter()
        .filter(|(agents, _)| agents.iter().any(|agent| agent == crate::brand::ID))
        .flat_map(|(_, rules)| rules.iter())
        .collect::<Vec<_>>();
    let rules = if named.is_empty() {
        groups
            .iter()
            .filter(|(agents, _)| agents.iter().any(|agent| agent == "*"))
            .flat_map(|(_, rules)| rules.iter())
            .collect::<Vec<_>>()
    } else {
        named
    };
    rules
        .into_iter()
        .filter(|rule| !rule.pattern.is_empty() && robots_pattern_matches(&rule.pattern, path))
        .max_by(|left, right| {
            robots_pattern_weight(&left.pattern)
                .cmp(&robots_pattern_weight(&right.pattern))
                .then_with(|| left.allow.cmp(&right.allow))
        })
        .is_none_or(|rule| rule.allow)
}

fn robots_groups(body: &str) -> Vec<(Vec<String>, Vec<RobotsRule>)> {
    let mut groups = Vec::new();
    let mut agents = Vec::new();
    let mut rules = Vec::new();
    for raw in body.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        if key == "user-agent" {
            if !rules.is_empty() {
                groups.push((std::mem::take(&mut agents), std::mem::take(&mut rules)));
            }
            agents.push(value.to_ascii_lowercase());
        } else if matches!(key.as_str(), "allow" | "disallow") && !agents.is_empty() {
            rules.push(RobotsRule {
                allow: key == "allow",
                pattern: value.into(),
            });
        }
    }
    if !agents.is_empty() {
        groups.push((agents, rules));
    }
    groups
}

fn robots_pattern_weight(pattern: &str) -> usize {
    pattern
        .chars()
        .filter(|character| !matches!(character, '*' | '$'))
        .count()
}

fn robots_pattern_matches(pattern: &str, path: &str) -> bool {
    let anchored = pattern.ends_with('$');
    let pattern = pattern.trim_end_matches('$');
    let parts = pattern.split('*').collect::<Vec<_>>();
    let mut cursor = 0usize;
    for (index, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        let Some(relative) = path[cursor..].find(part) else {
            return false;
        };
        if index == 0 && !pattern.starts_with('*') && relative != 0 {
            return false;
        }
        cursor += relative + part.len();
    }
    !anchored || cursor == path.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eval_arguments_reserve_the_never_stuck_mode() {
        assert_eq!(eval_model_argument(&[]).unwrap(), None);
        assert_eq!(
            eval_model_argument(&["--model".into(), "mock/model".into()]).unwrap(),
            Some("mock/model".into())
        );
        assert!(eval_model_argument(&["--model".into()]).is_err());
        assert!(eval_model_argument(&["one".into(), "two".into()]).is_err());
    }

    #[test]
    fn saudi_verifier_honours_named_groups_wildcards_and_longest_match() {
        let named = concat!(
            "User-agent: *\nAllow: /\n\nUser-agent: ",
            crate::brand::product_name!(),
            "\nDisallow: /private/*\nAllow: /private/public/*.xml$\n"
        );
        assert!(!robots_path_allowed(named, "/private/report.xml"));
        assert!(robots_path_allowed(named, "/private/public/report.xml"));
        assert!(!robots_path_allowed(
            named,
            "/private/public/report.xml?draft"
        ));
    }

    #[test]
    fn saudi_verifier_loads_every_shipped_register_host() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf();
        let entries = coverage_register(&root).unwrap();
        assert_eq!(entries.len(), 75);
        let ids = entries
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<BTreeSet<_>>();
        assert_eq!(ids.len(), entries.len());
        assert!(entries.iter().all(|entry| !entry.hosts.is_empty()));
        assert!(entries.iter().all(|entry| !entry.routes.is_empty()));
    }
}

fn fail(error: String) -> ExitCode {
    eprintln!("error: {error}");
    ExitCode::FAILURE
}
