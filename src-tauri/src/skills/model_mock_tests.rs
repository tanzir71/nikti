use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use chrono::Utc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    contracts::{
        ArtifactKind, DatasetColumn, EvidenceCard, EvidenceKind, SkillDataset, SkillPlan,
        SourceKind,
    },
    index::database::Database,
    llm::preflight::InferenceManager,
    runtime::threads,
};

use super::{narrate, plan, select};

#[tokio::test]
async fn mock_provider_drives_selection_planning_and_verified_narration() {
    let server = MockToolServer::start();
    let database = Database::open_in_memory().unwrap();
    let thread = threads::create(
        &database,
        crate::contracts::NewThreadInput {
            title: "Model-backed skill fixture".into(),
            kind: crate::contracts::ThreadKind::Review,
            scope: "portfolio".into(),
            period: None,
        },
    )
    .unwrap();
    database
        .with_connection(|connection| {
            connection.execute_batch(
                "INSERT INTO entities (id, kind, canonical_name, aliases, in_portfolio)
                 VALUES ('alpha', 'company', 'Alpha', '[]', 1);
                 INSERT INTO documents (id, source, content_hash) VALUES ('doc', 'local', 'hash');
                 INSERT INTO facts (
                   backend_record_id, company_id, metric, period, value, unit,
                   source_document_id, source_page, source_bbox, fetched_at,
                   adapter_id, adapter_version
                 ) VALUES ('fact', 'alpha', 'revenue', 'FY2024', '125', 'SAR',
                   'doc', 1, '{}', 1, 'fixture', 'v1');",
            )?;
            Ok(())
        })
        .unwrap();
    let inference = InferenceManager::ready_for_test(&server.base_url());
    let cancellation = CancellationToken::new();

    let selected = select::select_with_inference(
        &database,
        &inference,
        Some(thread.id),
        "Run ratio analysis for the company",
        &cancellation,
    )
    .await;
    assert_eq!(selected.skill_id.as_deref(), Some("ratio_analysis"));
    assert!(
        !selected.requires_confirmation,
        "selection fallback or low confidence: {selected:?}; requests={}",
        server.requests()
    );

    let planned = plan::plan_with_inference(
        &database,
        &inference,
        thread.id,
        "ratio_analysis",
        "Analyze profitability",
        &cancellation,
    )
    .await
    .unwrap();
    assert_eq!(planned.parameters["entities"], serde_json::json!(["alpha"]));
    assert_eq!(
        planned.parameters["metrics"],
        serde_json::json!(["revenue"])
    );
    assert_eq!(planned.parameters["periods"], serde_json::json!(["FY2024"]));

    let card = EvidenceCard {
        id: "E1".into(),
        kind: EvidenceKind::Fact,
        label: "Revenue".into(),
        summary: "Revenue momentum improved".into(),
        values: BTreeMap::new(),
        series_key: None,
        citation: None,
        source_kind: SourceKind::Derived,
        as_of: Utc::now(),
        confidence: 1.0,
        used_by: Vec::new(),
    };
    let dataset = SkillDataset {
        columns: vec![DatasetColumn {
            id: "metric".into(),
            label: "Metric".into(),
            unit: None,
        }],
        rows: Vec::new(),
        provenance: vec![card],
        gaps: Vec::new(),
        charts: Vec::new(),
        computed_at: Utc::now(),
        methodology: "fixture".into(),
    };
    let narration_plan = SkillPlan {
        id: Uuid::new_v4(),
        thread_id: thread.id,
        skill_id: "ratio_analysis".into(),
        request: "Explain the result".into(),
        summary: String::new(),
        parameters: serde_json::json!({}),
        outputs: vec![ArtifactKind::Xlsx],
        created_at: Utc::now(),
    };
    let narration = narrate::compose(
        &inference,
        &database,
        &narration_plan,
        &dataset,
        &cancellation,
    )
    .await
    .unwrap()
    .unwrap();
    assert!(narration.contains("Momentum improved"));
    assert_eq!(server.requests(), 2);
}

struct MockToolServer {
    address: std::net::SocketAddr,
    stop: Arc<AtomicBool>,
    requests: Arc<std::sync::atomic::AtomicUsize>,
    worker: Option<thread::JoinHandle<()>>,
}

impl MockToolServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let worker_stop = stop.clone();
        let worker_requests = requests.clone();
        let worker = thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                if worker_stop.load(Ordering::Acquire) {
                    break;
                }
                if let Some(body) = read_request(&mut stream) {
                    worker_requests.fetch_add(1, Ordering::AcqRel);
                    write_response(&mut stream, &body);
                }
            }
        });
        Self {
            address,
            stop,
            requests,
            worker: Some(worker),
        }
    }

    fn base_url(&self) -> String {
        format!("http://{}/v1", self.address)
    }

    fn requests(&self) -> usize {
        self.requests.load(Ordering::Acquire)
    }
}

impl Drop for MockToolServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.address);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Vec<u8>> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok()?;
    let started = Instant::now();
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => bytes.extend_from_slice(&buffer[..count]),
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut =>
            {
                break;
            }
            Err(_) => return None,
        }
        if let Some(header_end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&bytes[..header_end]);
            let length = headers
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .and_then(|value| value.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            let body_start = header_end + 4;
            if bytes.len() >= body_start + length {
                return Some(bytes[body_start..body_start + length].to_vec());
            }
        }
        if started.elapsed() > Duration::from_secs(10) {
            break;
        }
    }
    None
}

fn write_response(stream: &mut TcpStream, request: &[u8]) {
    let request: serde_json::Value = serde_json::from_slice(request).unwrap();
    let name = request["tools"][0]["function"]["name"].as_str().unwrap();
    let arguments = match name {
        "select_skill" => serde_json::json!({ "skill_id": "ratio_analysis" }),
        "plan_skill" => serde_json::json!({
            "entities": "alpha", "metrics": "revenue", "periods": "FY2024",
            "emphasis": "profitability quality"
        }),
        "narrate_skill_result" => serde_json::json!({
            "claim": "Momentum improved", "card_ids": "E1", "unsupported": ""
        }),
        other => panic!("unexpected tool {other}"),
    };
    let response = serde_json::json!({
        "model": "mock-model",
        "provider": "local-mock",
        "choices": [{
            "message": {
                "content": null,
                "tool_calls": [{ "function": { "name": name, "arguments": arguments.to_string() } }]
            },
            "finish_reason": "tool_calls"
        }],
        "usage": { "prompt_tokens": 10, "completion_tokens": 4 }
    })
    .to_string();
    let head = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        response.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(response.as_bytes()).unwrap();
    // Close the HTTP fixture gracefully on Windows; dropping a socket with
    // unread bytes can reset the next request instead of delivering the response.
    stream.flush().unwrap();
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let mut remaining = Vec::new();
    let _ = stream.read_to_end(&mut remaining);
}
