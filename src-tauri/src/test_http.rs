use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::{
    Request, Response, StatusCode,
    body::Incoming,
    header::{HeaderName, HeaderValue},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use std::{
    collections::BTreeMap,
    convert::Infallible,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Debug)]
pub(crate) struct RecordedRequest {
    pub body: Vec<u8>,
    headers: BTreeMap<String, String>,
}

impl RecordedRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

pub(crate) struct FixtureResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    delay: Duration,
    after_delay: Option<Box<dyn FnOnce() + Send>>,
}

impl FixtureResponse {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.into(),
            delay: Duration::ZERO,
            after_delay: None,
        }
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn delay(mut self, duration: Duration) -> Self {
        self.delay = duration;
        self
    }

    pub fn after_delay(mut self, callback: impl FnOnce() + Send + 'static) -> Self {
        self.after_delay = Some(Box::new(callback));
        self
    }
}

pub(crate) struct FixtureServer {
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<Vec<RecordedRequest>>,
}

impl FixtureServer {
    pub async fn finish(mut self) -> Vec<RecordedRequest> {
        self.shutdown.take().unwrap().send(()).unwrap();
        self.task.await.unwrap()
    }
}

/// Runs a bounded HTTP/1 fixture with protocol-managed connection shutdown.
/// The caller stops it only after the client consumed every response, avoiding
/// Windows RST races from closing a socket while reqwest is still reading it.
pub(crate) async fn server<F>(expected_requests: usize, responder: F) -> (String, FixtureServer)
where
    F: Fn(usize, &RecordedRequest) -> FixtureResponse + Send + Sync + 'static,
{
    assert!(expected_requests > 0);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let responder = Arc::new(responder);
    let requests = Arc::new(Mutex::new(Vec::with_capacity(expected_requests)));
    let next_index = Arc::new(AtomicUsize::new(0));
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let (stop_tx, mut stop_rx) = tokio::sync::oneshot::channel();

    let task = tokio::spawn(async move {
        let mut connections = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                accepted = listener.accept() => {
                    let (socket, _) = accepted.unwrap();
                    let responder = responder.clone();
                    let requests = requests.clone();
                    let next_index = next_index.clone();
                    let mut shutdown_rx = shutdown_rx.clone();
                    connections.spawn(async move {
                        let service = service_fn(move |request: Request<Incoming>| {
                            let responder = responder.clone();
                            let requests = requests.clone();
                            let next_index = next_index.clone();
                            async move {
                                let (parts, body) = request.into_parts();
                                let body = body.collect().await.unwrap().to_bytes().to_vec();
                                let headers = parts
                                    .headers
                                    .iter()
                                    .filter_map(|(name, value)| {
                                        value.to_str().ok().map(|value| {
                                            (name.as_str().to_ascii_lowercase(), value.to_owned())
                                        })
                                    })
                                    .collect();
                                let recorded = RecordedRequest { body, headers };
                                let index = next_index.fetch_add(1, Ordering::SeqCst);
                                assert!(
                                    index < expected_requests,
                                    "fixture received an unexpected request"
                                );
                                requests.lock().unwrap().push((index, recorded.clone()));
                                let mut fixture = responder(index, &recorded);
                                if !fixture.delay.is_zero() {
                                    tokio::time::sleep(fixture.delay).await;
                                }
                                if let Some(callback) = fixture.after_delay.take() {
                                    callback();
                                }
                                let mut response = Response::new(Full::new(Bytes::from(fixture.body)));
                                *response.status_mut() = StatusCode::from_u16(fixture.status).unwrap();
                                for (name, value) in fixture.headers {
                                    response.headers_mut().insert(
                                        HeaderName::try_from(name).unwrap(),
                                        HeaderValue::try_from(value).unwrap(),
                                    );
                                }
                                Ok::<_, Infallible>(response)
                            }
                        });
                        let connection = http1::Builder::new()
                            .serve_connection(TokioIo::new(socket), service);
                        tokio::pin!(connection);
                        let result = tokio::select! {
                            result = &mut connection => result,
                            changed = shutdown_rx.changed() => {
                                if changed.is_ok() {
                                    connection.as_mut().graceful_shutdown();
                                }
                                connection.await
                            }
                        };
                        if let Err(error) = result {
                            panic!("fixture HTTP connection failed: {error}");
                        }
                    });
                }
                _ = &mut stop_rx => break,
            }
        }
        drop(listener);
        let _ = shutdown_tx.send(true);
        let completed = tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(result) = connections.join_next().await {
                result.unwrap();
            }
        })
        .await;
        if completed.is_err() {
            connections.abort_all();
            panic!("fixture HTTP connections did not close after shutdown");
        }
        let mut requests = Arc::try_unwrap(requests).unwrap().into_inner().unwrap();
        requests.sort_by_key(|(index, _)| *index);
        let requests: Vec<_> = requests.into_iter().map(|(_, request)| request).collect();
        assert_eq!(requests.len(), expected_requests, "fixture request count");
        requests
    });
    (
        url,
        FixtureServer {
            shutdown: Some(stop_tx),
            task,
        },
    )
}
