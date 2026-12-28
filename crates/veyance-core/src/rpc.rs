use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};

use crate::filename::validate_download_url;
use crate::metrics::read_process_memory;
use crate::model::{
    APP_VERSION, AddDownloadRequest, CaptureConfirmation, DownloadId, DownloadStatus,
    EngineSnapshot,
};

const MAX_REQUEST_BYTES: usize = 65_536;

pub enum RpcCommand {
    AddDownload(Box<AddDownloadRequest>),
    ConfirmCapture(Box<CaptureConfirmation>),
    Pause(DownloadId),
    Resume(DownloadId),
    Retry(DownloadId),
    PauseAll,
    ResumeAll,
}

pub struct RpcServerHandle {
    pub address: String,
    pub port: u16,
    stop_tx: watch::Sender<bool>,
    join: tokio::task::JoinHandle<()>,
}

impl RpcServerHandle {
    pub fn stop(self) {
        let _ = self.stop_tx.send(true);
        self.join.abort();
    }
}

#[derive(Deserialize)]
struct RpcAddPayload {
    url: String,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    save_dir: Option<PathBuf>,
    #[serde(default)]
    queue_id: Option<String>,
    #[serde(default)]
    mirrors: Vec<String>,
    #[serde(default)]
    referer: Option<String>,
    #[serde(default)]
    headers: Vec<(String, String)>,
    #[serde(default)]
    expected_checksum: Option<String>,
    #[serde(default)]
    confirm: bool,
    #[serde(default)]
    size_bytes: Option<u64>,
    #[serde(default)]
    mime_type: Option<String>,
}

#[derive(Serialize)]
struct RpcDownloadSummary {
    id: DownloadId,
    url: String,
    filename: String,
    status: DownloadStatus,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    speed_bps: u64,
    queue_id: String,
}

#[derive(Serialize)]
struct RpcHealth {
    ok: bool,
    app: &'static str,
    version: &'static str,
    active: usize,
    queued: usize,
    total_speed_bps: u64,
    ram_bytes: u64,
}

pub async fn start_rpc_server(
    port: u16,
    token: String,
    snapshot: Arc<RwLock<Arc<EngineSnapshot>>>,
    cmd_tx: mpsc::UnboundedSender<RpcCommand>,
) -> Result<RpcServerHandle, String> {
    let bind_addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&bind_addr)
        .await
        .map_err(|e| format!("Failed to bind RPC server on {bind_addr}: {e}"))?;
    let actual_addr = listener
        .local_addr()
        .map(|a| a.to_string())
        .unwrap_or(bind_addr);

    let (stop_tx, mut stop_rx) = watch::channel(false);
    let token = Arc::new(token);

    let join = tokio::spawn(async move {
        loop {
            tokio::select! {
                res = listener.accept() => {
                    let Ok((stream, _)) = res else {
                        continue;
                    };
                    let token = token.clone();
                    let snapshot = snapshot.clone();
                    let cmd_tx = cmd_tx.clone();
                    tokio::spawn(async move {
                        handle_connection(stream, token, snapshot, cmd_tx).await;
                    });
                }
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
            }
        }
    });

    Ok(RpcServerHandle {
        address: actual_addr,
        port,
        stop_tx,
        join,
    })
}

async fn handle_connection(
    mut stream: TcpStream,
    token: Arc<String>,
    snapshot: Arc<RwLock<Arc<EngineSnapshot>>>,
    cmd_tx: mpsc::UnboundedSender<RpcCommand>,
) {
    let read_res =
        tokio::time::timeout(Duration::from_secs(5), read_http_request(&mut stream)).await;
    let Ok(Ok(raw)) = read_res else {
        let _ =
            write_json_response(&mut stream, "400 Bad Request", r#"{"error":"bad request"}"#).await;
        return;
    };

    let Some(header_end) = find_header_end(&raw) else {
        let _ = write_json_response(
            &mut stream,
            "400 Bad Request",
            r#"{"error":"malformed headers"}"#,
        )
        .await;
        return;
    };

    let head = String::from_utf8_lossy(&raw[..header_end]);
    let body = &raw[header_end + 4..];

    let mut lines = head.lines();
    let Some(request_line) = lines.next() else {
        let _ = write_json_response(
            &mut stream,
            "400 Bad Request",
            r#"{"error":"empty request"}"#,
        )
        .await;
        return;
    };
    let mut req_parts = request_line.split_whitespace();
    let method = req_parts.next().unwrap_or("");
    let path = req_parts
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");

    let mut auth_header: Option<&str> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("authorization")
        {
            auth_header = Some(v.trim());
        }
    }

    if method == "GET" && path == "/api/v1/health" {
        let snap = read_snapshot(&snapshot);
        let mem = read_process_memory();
        let payload = RpcHealth {
            ok: true,
            app: "veyance",
            version: APP_VERSION,
            active: snap.active_count,
            queued: snap.queued_count,
            total_speed_bps: snap.total_speed_bps,
            ram_bytes: mem.working_set_bytes,
        };
        let json =
            serde_json::to_string(&payload).unwrap_or_else(|_| String::from(r#"{"ok":true}"#));
        let _ = write_json_response(&mut stream, "200 OK", &json).await;
        return;
    }

    let authorized = auth_header
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|provided| constant_time_eq(provided.as_bytes(), token.as_bytes()));

    if !authorized {
        let _ = write_json_response(
            &mut stream,
            "401 Unauthorized",
            r#"{"error":"unauthorized"}"#,
        )
        .await;
        return;
    }

    if method == "GET" && path == "/api/v1/downloads" {
        let snap = read_snapshot(&snapshot);
        let list: Vec<RpcDownloadSummary> = snap
            .downloads
            .iter()
            .map(|d| RpcDownloadSummary {
                id: d.id,
                url: d.url.clone(),
                filename: d.filename.clone(),
                status: d.status,
                downloaded_bytes: d.downloaded_bytes,
                total_bytes: d.total_bytes,
                speed_bps: d.speed_bps,
                queue_id: d.queue_id.clone(),
            })
            .collect();
        let json = serde_json::to_string(&list).unwrap_or_else(|_| String::from("[]"));
        let _ = write_json_response(&mut stream, "200 OK", &json).await;
        return;
    }

    if method == "POST" && path == "/api/v1/downloads" {
        let parsed: Result<RpcAddPayload, _> = serde_json::from_slice(body);
        match parsed {
            Ok(p) => {
                if validate_download_url(&p.url).is_err() {
                    let _ = write_json_response(
                        &mut stream,
                        "400 Bad Request",
                        r#"{"error":"invalid download url"}"#,
                    )
                    .await;
                    return;
                }
                let req = AddDownloadRequest {
                    url: p.url,
                    save_dir: p.save_dir,
                    filename_override: p.filename,
                    max_connections: None,
                    expected_checksum: p.expected_checksum,
                    start_immediately: true,
                    queue_id: p.queue_id,
                    speed_limit_bps: None,
                    mirrors: p.mirrors,
                    referer: p.referer,
                    headers: p.headers,
                };
                if p.confirm {
                    let capture = CaptureConfirmation {
                        request: req,
                        size_bytes: p.size_bytes.filter(|&n| n > 0),
                        mime_type: p
                            .mime_type
                            .map(|m| m.trim().to_owned())
                            .filter(|m| !m.is_empty()),
                    };
                    let _ = cmd_tx.send(RpcCommand::ConfirmCapture(Box::new(capture)));
                    let _ = write_json_response(
                        &mut stream,
                        "202 Accepted",
                        r#"{"accepted":true,"confirming":true}"#,
                    )
                    .await;
                } else {
                    let _ = cmd_tx.send(RpcCommand::AddDownload(Box::new(req)));
                    let _ =
                        write_json_response(&mut stream, "202 Accepted", r#"{"accepted":true}"#)
                            .await;
                }
            }
            Err(_) => {
                let _ = write_json_response(
                    &mut stream,
                    "400 Bad Request",
                    r#"{"error":"invalid json payload"}"#,
                )
                .await;
            }
        }
        return;
    }

    if method == "POST" && path == "/api/v1/downloads/pause-all" {
        let _ = cmd_tx.send(RpcCommand::PauseAll);
        let _ = write_json_response(&mut stream, "200 OK", r#"{"ok":true}"#).await;
        return;
    }

    if method == "POST" && path == "/api/v1/downloads/resume-all" {
        let _ = cmd_tx.send(RpcCommand::ResumeAll);
        let _ = write_json_response(&mut stream, "200 OK", r#"{"ok":true}"#).await;
        return;
    }

    if method == "POST"
        && let Some(rest) = path.strip_prefix("/api/v1/downloads/")
    {
        if let Some(id_str) = rest.strip_suffix("/pause")
            && let Ok(id) = id_str.parse::<DownloadId>()
        {
            let _ = cmd_tx.send(RpcCommand::Pause(id));
            let _ = write_json_response(&mut stream, "200 OK", r#"{"ok":true}"#).await;
            return;
        }
        if let Some(id_str) = rest.strip_suffix("/resume")
            && let Ok(id) = id_str.parse::<DownloadId>()
        {
            let _ = cmd_tx.send(RpcCommand::Resume(id));
            let _ = write_json_response(&mut stream, "200 OK", r#"{"ok":true}"#).await;
            return;
        }
        if let Some(id_str) = rest.strip_suffix("/retry")
            && let Ok(id) = id_str.parse::<DownloadId>()
        {
            let _ = cmd_tx.send(RpcCommand::Retry(id));
            let _ = write_json_response(&mut stream, "200 OK", r#"{"ok":true}"#).await;
            return;
        }
    }

    let _ = write_json_response(&mut stream, "404 Not Found", r#"{"error":"not found"}"#).await;
}

async fn read_http_request(stream: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let mut expected_total: Option<usize> = None;

    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        if buf.len() + n > MAX_REQUEST_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "request too large",
            ));
        }
        buf.extend_from_slice(&chunk[..n]);

        if expected_total.is_none()
            && let Some(header_end) = find_header_end(&buf)
        {
            let head = String::from_utf8_lossy(&buf[..header_end]);
            let content_len = head
                .lines()
                .find_map(|line| {
                    let (k, v) = line.split_once(':')?;
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        v.trim().parse::<usize>().ok()
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            let Some(total) = header_end
                .checked_add(4)
                .and_then(|v| v.checked_add(content_len))
            else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "content-length overflow",
                ));
            };
            if total > MAX_REQUEST_BYTES {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "request body too large",
                ));
            }
            expected_total = Some(total);
        }

        if let Some(total) = expected_total
            && buf.len() >= total
        {
            break;
        }
    }
    Ok(buf)
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn read_snapshot(shared: &Arc<RwLock<Arc<EngineSnapshot>>>) -> Arc<EngineSnapshot> {
    match shared.read() {
        Ok(g) => g.clone(),
        Err(p) => p.into_inner().clone(),
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn write_json_response(
    stream: &mut TcpStream,
    status: &str,
    body: &str,
) -> std::io::Result<()> {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await
}
