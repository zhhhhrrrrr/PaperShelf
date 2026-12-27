use super::*;
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const DEFAULT_PORT: u16 = 23119;

#[derive(Clone, Debug)]
pub enum ConnectorEvent {
    Imported {
        uid: String,
        title: String,
        topic: Option<String>,
        duplicate: bool,
    },
    AssignTopic {
        uid: String,
        topic: String,
    },
    Error(String),
}

#[derive(Clone, Debug, Default)]
struct PendingItemMeta {
    title: String,
    authors: Vec<String>,
    venue: String,
    year: Option<u16>,
    doi: String,
    arxiv_id: String,
}

#[derive(Default)]
struct SessionRecord {
    target_topic: Option<String>,
    items: HashMap<String, PendingItemMeta>,
    last_item: Option<PendingItemMeta>,
    imported_uids: Vec<String>,
}

struct SharedState {
    vault_root: PathBuf,
    topics: Mutex<Vec<String>>,
    sessions: Mutex<HashMap<String, SessionRecord>>,
    tx: async_channel::Sender<ConnectorEvent>,
    running: AtomicBool,
    imported_count: Mutex<usize>,
}

pub struct ConnectorState {
    pub rx: async_channel::Receiver<ConnectorEvent>,
    pub bound_addr: Option<SocketAddr>,
    pub status_text: String,
    shared: Arc<SharedState>,
}

impl ConnectorState {
    pub fn start(vault_root: PathBuf, topics: Vec<String>, enabled: bool) -> Self {
        let addr = format!("127.0.0.1:{DEFAULT_PORT}");
        Self::start_on(&addr, vault_root, topics, enabled)
    }

    pub fn start_on(addr: &str, vault_root: PathBuf, topics: Vec<String>, enabled: bool) -> Self {
        let (tx, rx) = async_channel::unbounded();
        let shared = Arc::new(SharedState {
            vault_root,
            topics: Mutex::new(topics),
            sessions: Mutex::new(HashMap::new()),
            tx,
            running: AtomicBool::new(false),
            imported_count: Mutex::new(0),
        });
        let mut st = Self {
            rx,
            bound_addr: None,
            status_text: "未开启".into(),
            shared,
        };
        if enabled {
            st.restart(addr);
        }
        st
    }

    pub fn sync_topics(&self, topics: &[String]) {
        if let Ok(mut guard) = self.shared.topics.lock() {
            *guard = topics.to_vec();
        }
    }

    pub fn imported_count(&self) -> usize {
        self.shared.imported_count.lock().map(|g| *g).unwrap_or(0)
    }

    pub fn stop(&mut self) {
        self.shared.running.store(false, Ordering::SeqCst);
        self.bound_addr = None;
        self.status_text = "已关闭".into();
    }

    pub fn restart(&mut self, addr: &str) {
        self.stop();
        match TcpListener::bind(addr) {
            Ok(listener) => {
                let local = listener.local_addr().ok();
                let _ = listener.set_nonblocking(true);
                self.shared.running.store(true, Ordering::SeqCst);
                self.bound_addr = local;
                self.status_text = match local {
                    Some(a) => format!("运行中（{}）", a),
                    None => format!("运行中（{addr}）"),
                };
                let shared = Arc::clone(&self.shared);
                std::thread::spawn(move || serve_loop(listener, shared));
            }
            Err(e) => {
                self.bound_addr = None;
                self.status_text = format!("端口 {addr} 监听失败（可能被其他程序占用）：{e}");
            }
        }
    }
}

impl Drop for ConnectorState {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::SeqCst);
    }
}

fn serve_loop(listener: TcpListener, shared: Arc<SharedState>) {
    while shared.running.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                // On Windows, accepted sockets inherit non-blocking mode from the listener.
                // Switch back to blocking so multi-segment HTTP requests (saveItems / saveAttachment)
                // wait for the full body instead of failing immediately with WSAEWOULDBLOCK (10035).
                let _ = stream.set_nonblocking(false);
                let sh = Arc::clone(&shared);
                std::thread::spawn(move || {
                    if let Err(e) = handle_connection(stream, sh) {
                        log_connector(&format!("conn err: {e}"));
                    }
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(120));
            }
        }
    }
}

struct HttpRequest {
    method: String,
    path: String,
    query: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest, String> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);

    let mut request_line = String::new();
    let n = reader
        .read_line(&mut request_line)
        .map_err(|e| format!("read request line: {e}"))?;
    if n == 0 {
        return Err("empty request".into());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_uppercase();
    let raw_path = parts.next().unwrap_or("/");
    let (path, query) = match raw_path.split_once('?') {
        Some((p, q)) => (p.to_owned(), q.to_owned()),
        None => (raw_path.to_owned(), String::new()),
    };

    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        let bytes = reader
            .read_line(&mut line)
            .map_err(|e| format!("read header: {e}"))?;
        if bytes == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }

    if headers
        .get("expect")
        .is_some_and(|v| v.eq_ignore_ascii_case("100-continue"))
    {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }

    let is_chunked = headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
    let mut body = Vec::new();
    if is_chunked {
        loop {
            let mut size_line = String::new();
            let bytes = reader
                .read_line(&mut size_line)
                .map_err(|e| format!("read chunk size: {e}"))?;
            if bytes == 0 {
                break;
            }
            let hex = size_line.trim().split(';').next().unwrap_or("").trim();
            let chunk_len = usize::from_str_radix(hex, 16).unwrap_or(0);
            if chunk_len == 0 {
                let mut trailing = String::new();
                let _ = reader.read_line(&mut trailing);
                break;
            }
            if body.len().saturating_add(chunk_len) > 256 * 1024 * 1024 {
                return Err("payload too large".into());
            }
            let mut chunk = vec![0u8; chunk_len];
            reader
                .read_exact(&mut chunk)
                .map_err(|e| format!("read chunk body: {e}"))?;
            body.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            let _ = reader.read_exact(&mut crlf);
        }
    } else if let Some(len) = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    {
        if len > 256 * 1024 * 1024 {
            return Err("payload too large".into());
        }
        body.resize(len, 0);
        if len > 0 {
            reader
                .read_exact(&mut body)
                .map_err(|e| format!("read body: {e}"))?;
        }
    }

    Ok(HttpRequest {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         X-Zotero-Version: 7.0.15\r\n\
         X-Zotero-Connector-API-Version: 3\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Headers: Content-Type, X-Metadata, X-Zotero-Connector-API-Version, X-Zotero-Version\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn log_connector(msg: &str) {
    let dir = std::env::temp_dir().join("papershelf_connector");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("connector.log");
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 256 * 1024 {
            let _ = fs::remove_file(&path);
        }
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

fn handle_connection(mut stream: TcpStream, shared: Arc<SharedState>) -> Result<(), String> {
    let req = read_http_request(&mut stream)?;
    if req.method == "OPTIONS" {
        let _ = write_http_response(&mut stream, 204, "No Content", "text/plain", b"");
        return Ok(());
    }
    log_connector(&format!(
        "{} {}?{} (body={}B)",
        req.method,
        req.path,
        req.query,
        req.body.len()
    ));

    match req.path.as_str() {
        "/connector/ping" => {
            let html = b"<!DOCTYPE html><html><head><title>Zotero is running</title></head><body>Zotero is running</body></html>";
            let _ = write_http_response(&mut stream, 200, "OK", "text/html; charset=utf-8", html);
        }
        "/connector/getSelectedCollection" => {
            let topics = shared
                .topics
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let mut targets = Vec::with_capacity(topics.len() + 1);
            targets.push(serde_json::json!({
                "id": "L1",
                "name": "PaperShelf 论文库",
                "level": 0,
                "recent": true,
                "editable": true,
                "filesEditable": true
            }));
            for (idx, topic) in topics.iter().enumerate() {
                targets.push(serde_json::json!({
                    "id": format!("C{}", idx + 1),
                    "name": topic,
                    "level": 1,
                    "editable": true,
                    "filesEditable": true
                }));
            }
            let payload = serde_json::json!({
                "libraryID": 1,
                "libraryName": "PaperShelf 论文库",
                "libraryEditable": true,
                "filesEditable": true,
                "editable": true,
                "id": null,
                "name": "PaperShelf 论文库",
                "targets": targets
            });
            let bytes = serde_json::to_vec(&payload).unwrap_or_else(|_| b"{}".to_vec());
            let _ = write_http_response(&mut stream, 200, "OK", "application/json; charset=utf-8", &bytes);
        }
        "/connector/saveItems" => {
            handle_save_items(&req.body, &shared);
            let _ = write_http_response(&mut stream, 201, "Created", "application/json", b"{}");
        }
        "/connector/updateSession" => {
            handle_update_session(&req.body, &shared);
            let _ = write_http_response(&mut stream, 200, "OK", "application/json", b"{}");
        }
        "/connector/saveAttachment"
        | "/connector/saveStandaloneAttachment"
        | "/connector/saveSingleFile" => {
            match handle_save_attachment(&req, &shared) {
                Ok(()) => {
                    let _ = write_http_response(&mut stream, 201, "Created", "application/json", b"{}");
                }
                Err(e) => {
                    let _ = shared.tx.try_send(ConnectorEvent::Error(e.clone()));
                    let body = serde_json::json!({ "error": e }).to_string();
                    let _ = write_http_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        "application/json",
                        body.as_bytes(),
                    );
                }
            }
        }
        "/connector/saveSnapshot" => {
            let _ = write_http_response(&mut stream, 201, "Created", "application/json", b"{}");
        }
        _ => {
            let _ = write_http_response(&mut stream, 200, "OK", "application/json", b"{}");
        }
    }
    Ok(())
}

fn extract_year(raw: &str) -> Option<u16> {
    let bytes = raw.as_bytes();
    for win in bytes.windows(4) {
        if win.iter().all(|b| b.is_ascii_digit()) {
            if let Ok(s) = std::str::from_utf8(win) {
                if let Ok(y) = s.parse::<u16>() {
                    if (1900..=2100).contains(&y) {
                        return Some(y);
                    }
                }
            }
        }
    }
    None
}

fn extract_arxiv_from_str(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if let Some(pos) = lower.find("arxiv:") {
        let rest = &raw[pos + 6..];
        let token: String = rest
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '/'))
            .collect();
        if !token.is_empty() {
            return token;
        }
    }
    if let Some(pos) = lower.find("arxiv.org/abs/") {
        let rest = &raw[pos + 14..];
        let token: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '/'))
            .collect();
        if !token.is_empty() {
            return token;
        }
    }
    String::new()
}

fn parse_zotero_item(item: &serde_json::Value) -> (String, PendingItemMeta) {
    let id = item
        .get("id")
        .and_then(|v| {
            v.as_str()
                .map(|s| s.to_owned())
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        })
        .unwrap_or_default();
    let title = item
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    let mut authors = Vec::new();
    if let Some(arr) = item.get("creators").and_then(|v| v.as_array()) {
        for c in arr {
            let last = c.get("lastName").and_then(|v| v.as_str()).unwrap_or("").trim();
            let first = c.get("firstName").and_then(|v| v.as_str()).unwrap_or("").trim();
            let name = c.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
            let full = if !name.is_empty() {
                name.to_owned()
            } else if !first.is_empty() && !last.is_empty() {
                format!("{first} {last}")
            } else if !last.is_empty() {
                last.to_owned()
            } else {
                first.to_owned()
            };
            if !full.is_empty() {
                authors.push(full);
            }
        }
    }
    let venue = ["publicationTitle", "proceedingsTitle", "conferenceName", "bookTitle", "websiteTitle"]
        .iter()
        .find_map(|k| {
            item.get(*k)
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("")
        .to_owned();
    let year = item
        .get("date")
        .and_then(|v| v.as_str())
        .and_then(extract_year);
    let doi = item
        .get("DOI")
        .or_else(|| item.get("doi"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    let mut arxiv_id = item
        .get("extra")
        .and_then(|v| v.as_str())
        .map(extract_arxiv_from_str)
        .unwrap_or_default();
    if arxiv_id.is_empty() {
        if let Some(url) = item.get("url").and_then(|v| v.as_str()) {
            arxiv_id = extract_arxiv_from_str(url);
        }
    }
    (
        id,
        PendingItemMeta {
            title,
            authors,
            venue,
            year,
            doi,
            arxiv_id,
        },
    )
}

#[derive(Clone, Debug)]
struct PendingAttachment {
    url: String,
    referer: String,
    cookie: String,
}

fn is_pdf_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.ends_with(".pdf")
        || lower.contains(".pdf?")
        || lower.contains("/pdf/")
        || lower.contains("arxiv.org/pdf/")
}

fn extract_pdf_attachments(
    item: &serde_json::Value,
    page_uri: &str,
    arxiv_id: &str,
) -> Vec<PendingAttachment> {
    let mut out = Vec::new();
    let referer = if !page_uri.is_empty() {
        page_uri.to_owned()
    } else {
        item.get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned()
    };
    if let Some(atts) = item.get("attachments").and_then(|v| v.as_array()) {
        for att in atts {
            let url = att
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if url.is_empty() || !(url.starts_with("http://") || url.starts_with("https://")) {
                continue;
            }
            let mime = att
                .get("mimeType")
                .or_else(|| att.get("contentType"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let title = att
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if mime.contains("pdf") || is_pdf_url(url) || title.contains("pdf") {
                let cookie = att
                    .get("cookie")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_owned();
                if !out.iter().any(|x: &PendingAttachment| x.url == url) {
                    out.push(PendingAttachment {
                        url: url.to_owned(),
                        referer: referer.clone(),
                        cookie,
                    });
                }
            }
        }
    }
    if out.is_empty() && !arxiv_id.is_empty() {
        let clean = arxiv_id.trim().trim_start_matches("arXiv:").trim();
        if !clean.is_empty() {
            out.push(PendingAttachment {
                url: format!("https://arxiv.org/pdf/{clean}.pdf"),
                referer: referer.clone(),
                cookie: String::new(),
            });
        }
    }
    if out.is_empty() {
        if let Some(url) = item.get("url").and_then(|v| v.as_str()).map(|s| s.trim()) {
            if (url.starts_with("http://") || url.starts_with("https://")) && is_pdf_url(url) {
                out.push(PendingAttachment {
                    url: url.to_owned(),
                    referer,
                    cookie: String::new(),
                });
            }
        }
    }
    out
}

fn download_pdf_url(att: &PendingAttachment) -> Result<Vec<u8>, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = std::env::temp_dir().join("papershelf_connector");
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("创建临时目录失败：{e}"))?;
    let tmp_path = tmp_dir.join(format!("dl_{stamp}.pdf"));

    let mut cmd = std::process::Command::new("curl.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.args([
        "-fsSL",
        "--max-time",
        "60",
        "--connect-timeout",
        "15",
        "-A",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36",
        "-o",
    ]);
    cmd.arg(&tmp_path);
    if !att.referer.is_empty() {
        cmd.arg("-e").arg(&att.referer);
    }
    if !att.cookie.is_empty() {
        cmd.arg("-b").arg(&att.cookie);
    }
    cmd.arg(&att.url);

    let out = cmd
        .output()
        .map_err(|e| format!("调用 curl.exe 失败：{e}"))?;
    if !out.status.success() {
        let _ = fs::remove_file(&tmp_path);
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("下载失败（exit {}）", out.status)
        } else {
            stderr
        });
    }
    let bytes = fs::read(&tmp_path).map_err(|e| format!("读取下载文件失败：{e}"))?;
    let _ = fs::remove_file(&tmp_path);
    if bytes.len() < 5 || &bytes[..5] != b"%PDF-" {
        return Err("目标链接返回的不是 PDF（可能需要登录或验证码）".into());
    }
    Ok(bytes)
}

fn handle_save_items(body: &[u8], shared: &Arc<SharedState>) {
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(body) else {
        log_connector("saveItems: invalid json");
        return;
    };
    let session_id = val
        .get("sessionID")
        .and_then(|v| v.as_str())
        .unwrap_or("default")
        .to_owned();
    let page_uri = val
        .get("uri")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();

    let mut download_jobs: Vec<(String, String, Vec<PendingAttachment>)> = Vec::new();
    {
        let Ok(mut sessions) = shared.sessions.lock() else {
            return;
        };
        if sessions.len() > 64 {
            sessions.clear();
        }
        let rec = sessions.entry(session_id.clone()).or_default();
        if let Some(items) = val.get("items").and_then(|v| v.as_array()) {
            for item in items {
                let (id, meta) = parse_zotero_item(item);
                let atts = extract_pdf_attachments(item, &page_uri, &meta.arxiv_id);
                log_connector(&format!(
                    "saveItems: sess={session_id} id={id} title='{}' arxiv='{}' pdf_urls={}",
                    meta.title,
                    meta.arxiv_id,
                    atts.len()
                ));
                if !atts.is_empty() {
                    download_jobs.push((id.clone(), meta.title.clone(), atts));
                }
                if !id.is_empty() {
                    rec.items.insert(id, meta.clone());
                }
                if !meta.title.is_empty() {
                    rec.last_item = Some(meta);
                }
            }
        }
    }

    for (item_id, title, atts) in download_jobs {
        let sh = Arc::clone(shared);
        let sess = session_id.clone();
        std::thread::spawn(move || {
            let mut last_err = String::new();
            for att in &atts {
                log_connector(&format!("downloading pdf: {}", att.url));
                match download_pdf_url(att) {
                    Ok(bytes) => {
                        match import_pdf_bytes(&bytes, &sess, &item_id, title.clone(), &sh) {
                            Ok(()) => {
                                log_connector(&format!("imported from url: {}", att.url));
                                return;
                            }
                            Err(e) => {
                                log_connector(&format!("import failed: {e}"));
                                last_err = e;
                            }
                        }
                    }
                    Err(e) => {
                        log_connector(&format!("download failed ({}): {e}", att.url));
                        last_err = e;
                    }
                }
            }
            if !last_err.is_empty() {
                let label = if title.is_empty() { "该论文" } else { title.as_str() };
                let _ = sh.tx.try_send(ConnectorEvent::Error(format!(
                    "收到《{label}》，但自动拉取 PDF 失败（{last_err}）；可先打开 PDF 页面再点插件图标"
                )));
            }
        });
    }
}

fn resolve_target_topic(target: &str, shared: &SharedState) -> Option<String> {
    let rest = target.strip_prefix('C')?;
    let idx = rest.parse::<usize>().ok()?.checked_sub(1)?;
    let topics = shared.topics.lock().ok()?;
    topics.get(idx).cloned()
}

fn handle_update_session(body: &[u8], shared: &SharedState) {
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(body) else {
        return;
    };
    let session_id = val
        .get("sessionID")
        .and_then(|v| v.as_str())
        .unwrap_or("default")
        .to_owned();
    let target = val.get("target").and_then(|v| v.as_str()).unwrap_or("");
    let topic = resolve_target_topic(target, shared);
    let mut notify_uids = Vec::new();
    if let Ok(mut sessions) = shared.sessions.lock() {
        let rec = sessions.entry(session_id).or_default();
        rec.target_topic = topic.clone();
        if topic.is_some() {
            notify_uids = rec.imported_uids.clone();
        }
    }
    if let Some(tp) = topic {
        for uid in notify_uids {
            let _ = shared.tx.try_send(ConnectorEvent::AssignTopic {
                uid,
                topic: tp.clone(),
            });
        }
    }
}

fn is_pdf_payload(meta: &serde_json::Value, body: &[u8]) -> bool {
    if body.len() >= 5 && &body[..5] == b"%PDF-" {
        return true;
    }
    let ct = meta
        .get("contentType")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ct.contains("pdf") {
        return true;
    }
    let url = meta
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    url.ends_with(".pdf") || url.contains(".pdf?")
}

fn handle_save_attachment(req: &HttpRequest, shared: &SharedState) -> Result<(), String> {
    let meta: serde_json::Value = req
        .headers
        .get("x-metadata")
        .and_then(|raw| serde_json::from_str(raw).ok())
        .unwrap_or_else(|| serde_json::json!({}));

    if req.body.is_empty() || !is_pdf_payload(&meta, &req.body) {
        log_connector("saveAttachment: ignored non-PDF payload");
        return Ok(());
    }

    let session_id = meta
        .get("sessionID")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_owned())
        .or_else(|| query_param(&req.query, "sessionID"))
        .unwrap_or_else(|| "default".into());
    let parent_id = meta
        .get("parentItemID")
        .and_then(|v| {
            v.as_str()
                .map(|s| s.to_owned())
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        })
        .unwrap_or_default();

    let fallback_title = meta
        .get("title")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("full text pdf") && !s.eq_ignore_ascii_case("pdf"))
        .map(|s| s.trim_end_matches(".pdf").to_owned())
        .or_else(|| {
            meta.get("url")
                .and_then(|v| v.as_str())
                .and_then(|u| u.split('/').next_back())
                .map(|s| s.split('?').next().unwrap_or(s).trim_end_matches(".pdf").to_owned())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "Browser Paper".into());

    import_pdf_bytes(&req.body, &session_id, &parent_id, fallback_title, shared)
}

fn import_pdf_bytes(
    pdf_bytes: &[u8],
    session_id: &str,
    parent_id: &str,
    fallback_title: String,
    shared: &SharedState,
) -> Result<(), String> {
    let (pending, topic) = {
        let sessions = shared.sessions.lock().ok();
        let rec = sessions.as_ref().and_then(|m| m.get(session_id));
        let p = rec.and_then(|r| {
            if !parent_id.is_empty() {
                r.items.get(parent_id).cloned()
            } else {
                None
            }
            .or_else(|| r.last_item.clone())
        });
        let tp = rec.and_then(|r| r.target_topic.clone());
        (p, tp)
    };

    let title = pending
        .as_ref()
        .map(|p| p.title.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_owned())
        .unwrap_or_else(|| {
            if fallback_title.trim().is_empty() {
                "Browser Paper".into()
            } else {
                fallback_title
            }
        });

    let sha = import_trash::sha256_bytes(pdf_bytes);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = std::env::temp_dir().join("papershelf_connector");
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("创建临时目录失败：{e}"))?;
    let tmp_pdf = tmp_dir.join(format!("clip_{stamp}.pdf"));
    fs::write(&tmp_pdf, pdf_bytes).map_err(|e| format!("写入临时 PDF 失败：{e}"))?;

    // Check exact hash duplicate before importing
    let scanned = import_trash::scan_candidates(&shared.vault_root, &[tmp_pdf.clone()], false);
    if let Some(import_trash::DuplicateKind::ExactHash(prev)) =
        scanned.first().and_then(|c| c.duplicate.as_ref())
    {
        let _ = fs::remove_file(&tmp_pdf);
        let _ = shared.tx.try_send(ConnectorEvent::Imported {
            uid: String::new(),
            title: prev.clone(),
            topic,
            duplicate: true,
        });
        return Ok(());
    }

    let cand = import_trash::ImportCandidate {
        source: tmp_pdf.clone(),
        title: title.clone(),
        sha256: sha,
        suggested_topic: topic.clone(),
        duplicate: None,
        selected: true,
    };
    let mut eng = pdf::Engine::new().ok();
    let uid = import_trash::import_one_paper(
        &shared.vault_root,
        &cand,
        import_trash::ImportMode::Move,
        topic.as_deref(),
        eng.as_mut(),
    )?;
    let _ = fs::remove_file(&tmp_pdf);

    // Persist Zotero-extracted metadata into 资料信息.json if present
    if let Some(pm) = pending {
        if let Some(folder) = find_folder_by_uid(&shared.vault_root, &uid) {
            let mut paper_meta = metadata::PaperMeta {
                title: title.clone(),
                authors: pm.authors,
                venue: pm.venue,
                year: pm.year,
                doi: pm.doi,
                arxiv_id: pm.arxiv_id,
                source: "browser-connector".into(),
                confidence: 0.95,
                ..Default::default()
            };
            let json_path = folder.join("资料信息.json");
            if let Ok(raw) = fs::read_to_string(&json_path) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Ok(existing) = serde_json::from_value::<metadata::PaperMeta>(v["metadata"].clone()) {
                        if paper_meta.doi.is_empty() {
                            paper_meta.doi = existing.doi;
                        }
                        if paper_meta.arxiv_id.is_empty() {
                            paper_meta.arxiv_id = existing.arxiv_id;
                        }
                        if paper_meta.issn.is_empty() {
                            paper_meta.issn = existing.issn;
                        }
                        if paper_meta.year.is_none() {
                            paper_meta.year = existing.year;
                        }
                    }
                }
            }
            let _ = metadata::save_paper_meta_with_snapshot(&uid, &title, &folder, &paper_meta);
        }
    }

    if let Ok(mut sessions) = shared.sessions.lock() {
        sessions
            .entry(session_id.to_owned())
            .or_default()
            .imported_uids
            .push(uid.clone());
    }
    if let Ok(mut count) = shared.imported_count.lock() {
        *count += 1;
    }
    let _ = shared.tx.try_send(ConnectorEvent::Imported {
        uid,
        title,
        topic,
        duplicate: false,
    });
    Ok(())
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.is_empty() {
                return Some(v.to_owned());
            }
        }
    }
    None
}

fn find_folder_by_uid(vault_root: &Path, uid: &str) -> Option<PathBuf> {
    let db = vault_root.join("papers.db");
    let conn = rusqlite::Connection::open(db).ok()?;
    let folder: String = conn
        .query_row("SELECT folder FROM papers WHERE id = ?1", [uid], |r| r.get(0))
        .ok()?;
    Some(vault_root.join("论文").join(folder))
}

#[cfg(test)]
mod tests {
    use super::{ConnectorEvent, ConnectorState, find_folder_by_uid};
    use std::{
        fs,
        io::{Read, Write},
        net::{SocketAddr, TcpStream},
        time::{SystemTime, UNIX_EPOCH},
    };

    fn http_post(addr: SocketAddr, path: &str, headers: &[(&str, &str)], body: &[u8]) -> (u16, String) {
        let mut s = TcpStream::connect(addr).unwrap();
        let mut req = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n",
            body.len()
        );
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        s.write_all(body).unwrap();
        s.flush().unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        let status = resp
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(0);
        (status, resp)
    }

    #[test]
    fn connector_roundtrip_ping_collections_save_items_and_pdf_attachment() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("papershelf_conn_test_{stamp}"));
        fs::create_dir_all(tmp.join("论文")).unwrap();
        let conn = rusqlite::Connection::open(tmp.join("papers.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE papers (
                id TEXT PRIMARY KEY,
                title TEXT,
                archive_name TEXT,
                topics TEXT,
                keywords TEXT,
                status TEXT,
                starred INTEGER,
                summary TEXT,
                added_at TEXT,
                updated_at TEXT,
                folder TEXT,
                pdf_file TEXT,
                note_file TEXT,
                pdf_hash TEXT,
                page_count INTEGER
            );",
        )
        .unwrap();
        drop(conn);

        let st = ConnectorState::start_on("127.0.0.1:0", tmp.clone(), vec!["EEG解码".into()], true);
        let addr = st.bound_addr.expect("ephemeral bind");

        // 1. Ping
        let (code, resp) = http_post(addr, "/connector/ping", &[], b"");
        assert_eq!(code, 200);
        assert!(resp.contains("X-Zotero-Connector-API-Version: 3"));

        // 2. Collections
        let (code, resp) = http_post(addr, "/connector/getSelectedCollection", &[], b"{}");
        assert_eq!(code, 200);
        assert!(resp.contains("EEG解码"));
        assert!(resp.contains("\"id\":\"C1\""));
        assert!(resp.contains("\"filesEditable\":true"));

        // 3. saveItems + updateSession
        let items_json = serde_json::json!({
            "sessionID": "sess-1",
            "items": [{
                "id": "item-1",
                "title": "Neural Dynamics of Cortical Microcircuits",
                "creators": [{"firstName": "A. L.", "lastName": "Chen"}],
                "publicationTitle": "Nature Neuroscience",
                "date": "2024-05-01",
                "DOI": "10.1038/s41593-024-00001-x"
            }]
        })
        .to_string();
        let (code, _) = http_post(
            addr,
            "/connector/saveItems",
            &[("Content-Type", "application/json")],
            items_json.as_bytes(),
        );
        assert_eq!(code, 201);

        let upd = serde_json::json!({ "sessionID": "sess-1", "target": "C1" }).to_string();
        let (code, _) = http_post(
            addr,
            "/connector/updateSession",
            &[("Content-Type", "application/json")],
            upd.as_bytes(),
        );
        assert_eq!(code, 200);

        // 4. saveAttachment with minimal PDF bytes
        let pdf_bytes = b"%PDF-1.4\n1 0 obj <<>> endobj\ntrailer <<>>\n%%EOF\n";
        let xmeta = serde_json::json!({
            "sessionID": "sess-1",
            "parentItemID": "item-1",
            "title": "Full Text PDF",
            "contentType": "application/pdf"
        })
        .to_string();
        let (code, _) = http_post(
            addr,
            "/connector/saveAttachment",
            &[("X-Metadata", &xmeta), ("Content-Type", "application/pdf")],
            pdf_bytes,
        );
        assert_eq!(code, 201);

        let ev = st.rx.recv_blocking().unwrap();
        match ev {
            ConnectorEvent::Imported {
                uid,
                title,
                topic,
                duplicate,
            } => {
                assert!(!uid.is_empty());
                assert!(!duplicate);
                assert_eq!(title, "Neural Dynamics of Cortical Microcircuits");
                assert_eq!(topic.as_deref(), Some("EEG解码"));
                let folder = find_folder_by_uid(&tmp, &uid).unwrap();
                let info = fs::read_to_string(folder.join("资料信息.json")).unwrap();
                assert!(info.contains("Nature Neuroscience"));
                assert!(info.contains("10.1038/s41593-024-00001-x"));
                assert!(info.contains("A. L. Chen"));
            }
            other => panic!("unexpected event: {other:?}"),
        }

        let _ = fs::remove_dir_all(&tmp);
    }
}
