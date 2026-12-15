//! A raw HTTP/1.1 server on 127.0.0.1 for tests that must never reach the internet.
use qm_service::net::{AllowFn, NetPolicy};
use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};

/// One request as the server saw it; header names are lowercase.
#[derive(Debug, Clone)]
pub struct Req {
    pub path: String,
    pub headers: Vec<(String, String)>,
}

impl Req {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

type Handler = Arc<dyn Fn(&str, &Req) -> Option<Vec<u8>> + Send + Sync>;

/// The handler gets the server base URL and the request; `None` closes without answering.
pub struct Server {
    pub base: String,
    seen: Arc<Mutex<Vec<Req>>>,
}

impl Server {
    pub fn start(
        handler: impl Fn(&str, &Req) -> Option<Vec<u8>> + Send + Sync + 'static,
    ) -> Server {
        let handler: Handler = Arc::new(handler);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let own_base = base.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                if reader.read_line(&mut first).unwrap_or(0) == 0 {
                    continue;
                }
                let path = first
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .to_string();
                let mut headers = Vec::new();
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 && line != "\r\n" {
                    if let Some((k, v)) = line.trim_end().split_once(':') {
                        headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
                    }
                    line.clear();
                }
                let req = Req { path, headers };
                log.lock().unwrap().push(req.clone());
                if let Some(resp) = handler(&own_base, &req) {
                    let mut s = stream;
                    let _ = s.write_all(&resp);
                }
            }
        });
        Server { base, seen }
    }

    pub fn requests(&self) -> Vec<Req> {
        self.seen.lock().unwrap().clone()
    }
}

/// A full response with `body`.
pub fn http(status: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

pub fn json(status: &str, body: &str) -> Vec<u8> {
    http(status, "application/json", body.as_bytes())
}

/// Accepts only `http://127.0.0.1:<port>` URLs (every local test server). The index lives at
/// `<base>/api/v1/index.json` and github.com at `<base>`.
pub fn local_policy(base: &str) -> NetPolicy {
    let allow: AllowFn = Arc::new(|u: &str| {
        if u.starts_with("http://127.0.0.1:") {
            Ok(())
        } else {
            Err(format!("not allowed: {u}"))
        }
    });
    NetPolicy {
        index_url: format!("{base}/api/v1/index.json"),
        allow_index: allow.clone(),
        github_base: base.to_string(),
        allow_download: allow,
        release_key: qm_service::net::RELEASE_PUBLIC_KEY,
    }
}

/// A mod zip with `mod.json` and `qm.toml` at its root.
pub fn mod_zip(id: &str, version: &str) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        // A fixed time keeps the bytes (and so the SHA-256) the same on every call.
        let opts =
            zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
        zip.start_file("mod.json", opts).unwrap();
        let manifest = serde_json::json!({ "id": id, "name": id, "version": version });
        zip.write_all(manifest.to_string().as_bytes()).unwrap();
        zip.start_file("qm.toml", opts).unwrap();
        zip.write_all(format!("[manifest]\nversion = \"{version}\"\n").as_bytes())
            .unwrap();
        zip.finish().unwrap();
    }
    buf.into_inner()
}
