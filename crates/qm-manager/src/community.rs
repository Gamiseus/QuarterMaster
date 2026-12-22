use crate::storage::QuarterMasterPaths;
use qm_schema::security::SecurityScanReport;
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

const USER_AGENT: &str = "QuarterMaster-Launcher/1.0 (Mud and Blood Mod Manager)";
pub const CACHE_TTL_SECONDS: u64 = 900; // 15 minutes

/// Download `download_url` (size-capped, every hop checked by `allow`) into a temp zip under
/// `cache/downloads`; returns its path. Nothing in the library is touched.
pub fn download_to_temp(
    paths: &QuarterMasterPaths,
    download_url: &str,
    max_bytes: u64,
    allow: UrlCheck<'_>,
) -> Result<PathBuf, String> {
    let trimmed_url = download_url.trim();
    if trimmed_url.is_empty() {
        return Err("Download URL is required".to_string());
    }

    // Safety: Allow HTTPS downloads from GitHub, NexusMods, or user-approved hosts
    if !is_https_or_local(trimmed_url) {
        return Err("Only secure HTTPS download URLs are permitted".to_string());
    }

    let dl_dir = paths.cache_dir.join("downloads");
    fs::create_dir_all(&dl_dir).map_err(|e| format!("Failed to create download cache dir: {e}"))?;

    let filename = download_file_name(trimmed_url);

    let dest_file = dl_dir.join(format!(
        "qm_{}_{}",
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        filename
    ));

    let buffer = fetch_capped(trimmed_url, USER_AGENT, allow, max_bytes)?;

    if let Err(e) = fs::write(&dest_file, &buffer) {
        let _ = fs::remove_file(&dest_file);
        return Err(format!("Failed to write downloaded archive: {e}"));
    }
    Ok(dest_file)
}

/// Audit a downloaded `zip`, then import it with `policy` (`upgrade` | `replace` | `alongside`)
/// recording `source_url`. The zip is removed on every exit path.
pub fn install_downloaded(
    paths: &QuarterMasterPaths,
    zip: &Path,
    source_url: &str,
    expected_mod_id: Option<&str>,
    policy: &str,
) -> Result<Value, String> {
    let ids = expected_mod_id.map(|id| vec![id.to_string()]);
    install_downloaded_ids(paths, zip, source_url, ids, policy)
}

/// `install_downloaded` for the mods `ids` of a release (all of them when `None`).
pub fn install_downloaded_ids(
    paths: &QuarterMasterPaths,
    zip: &Path,
    source_url: &str,
    ids: Option<Vec<String>>,
    policy: &str,
) -> Result<Value, String> {
    let result = (|| {
        // Perform pre-flight safety audit on the zip archive
        let security_report = audit_remote_archive_safety(zip)?;
        let import_res = paths.import_mod_from_path_with_options(
            zip,
            Some(source_url.to_string()),
            false,
            ids,
            Some(policy.to_ascii_lowercase()),
        )?;
        Ok(json!({
            "ok": true,
            "import_summary": import_res,
            "security_audit": security_report,
        }))
    })();
    let _ = fs::remove_file(zip);
    result
}

/// Whether `url` is `https://`, or plain http to this machine itself (tests). The host is
/// compared whole, so `http://127.0.0.1.example.com` is not it.
pub fn is_https_or_local(url: &str) -> bool {
    url.starts_with("https://")
        || url::Url::parse(url)
            .is_ok_and(|u| u.scheme() == "http" && u.host_str() == Some("127.0.0.1"))
}

/// The name a download is kept under: the URL's last path segment when it is a plain
/// `.zip` name (letters, digits, `.`, `_`, `-`, no `..`), else `mod_download.zip`. The URL
/// is not trusted, so nothing that could be read as a path gets through.
fn download_file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = path.rsplit(['/', '\\']).next().unwrap_or("");
    let plain = !last.is_empty()
        && last.len() <= 120
        && last.ends_with(".zip")
        && !last.contains("..")
        && !last.starts_with('.')
        && last
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if plain {
        last.to_string()
    } else {
        "mod_download.zip".to_string()
    }
}

fn size_limit_error(max_bytes: u64) -> String {
    format!(
        "Download exceeds the size limit of {} MiB",
        max_bytes / (1024 * 1024)
    )
}

/// Checks one URL (the start URL and every redirect target) before it is requested.
pub type UrlCheck<'a> = &'a dyn Fn(&str) -> Result<(), String>;

/// Redirect hops followed after the first request.
pub const MAX_REDIRECTS: u32 = 5;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Reads a body, refusing a declared length above `max_bytes` and stopping with an error once
/// more than `max_bytes` bytes arrive.
pub fn cap_reader(
    declared: Option<u64>,
    reader: impl Read,
    max_bytes: u64,
) -> Result<Vec<u8>, String> {
    if declared.is_some_and(|len| len > max_bytes) {
        return Err(size_limit_error(max_bytes));
    }
    let mut buffer = Vec::new();
    reader
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut buffer)
        .map_err(|e| format!("Read error: {e}"))?;
    if buffer.len() as u64 > max_bytes {
        return Err(size_limit_error(max_bytes));
    }
    Ok(buffer)
}

/// What to do with one response: `Some(next_url)` to follow a redirect (already checked with
/// `allow`), `None` to read this response's body.
pub fn next_hop(
    current: &str,
    status: u16,
    location: Option<&str>,
    allow: UrlCheck<'_>,
) -> Result<Option<String>, String> {
    if !(300..400).contains(&status) {
        return Ok(None);
    }
    let location = location
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .ok_or_else(|| format!("Redirect {status} without a Location header"))?;
    let base = url::Url::parse(current).map_err(|e| format!("Invalid URL '{current}': {e}"))?;
    let next = base
        .join(location)
        .map_err(|e| format!("Invalid redirect location '{location}': {e}"))?
        .to_string();
    allow(&next)?;
    Ok(Some(next))
}

/// GET `start` and return its body, following up to `MAX_REDIRECTS` redirects by hand so `allow`
/// sees every hop before it is requested. Connect and per-read timeouts only (no total deadline).
pub fn fetch_capped(
    start: &str,
    user_agent: &str,
    allow: UrlCheck<'_>,
    max_bytes: u64,
) -> Result<Vec<u8>, String> {
    allow(start)?;
    let headers = [("User-Agent", user_agent.to_string())];
    let mut url = start.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let resp =
            http::get(&url, &headers).map_err(|e| format!("Download request failed: {e}"))?;
        if resp.status >= 400 {
            return Err(format!(
                "Download request failed: {url}: status code {}",
                resp.status
            ));
        }
        match next_hop(&url, resp.status, resp.header("Location").as_deref(), allow)? {
            Some(next) => url = next,
            None => {
                let declared = content_length(&resp);
                return cap_reader(declared, resp, max_bytes);
            }
        }
    }
    Err(format!(
        "Download request failed: more than {MAX_REDIRECTS} redirects"
    ))
}

/// GET `url` once without following redirects (`allow` checks it first). Returns the status
/// and the `Location` header; the body is not read. For github.com's `releases/latest`
/// redirect, which names the latest tag without the REST API.
pub fn fetch_head_location(
    url: &str,
    user_agent: &str,
    allow: UrlCheck<'_>,
) -> Result<(u16, Option<String>), String> {
    allow(url)?;
    let resp = http::get(url, &[("User-Agent", user_agent.to_string())])
        .map_err(|e| format!("Request failed: {e}"))?;
    Ok((resp.status, resp.header("Location")))
}

/// One final response from `fetch_conditional`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchResponse {
    pub status: u16,
    pub etag: Option<String>,
    pub body: Vec<u8>,
    /// GitHub said the rate limit is spent: `X-RateLimit-Remaining: 0` or a `Retry-After`
    /// (secondary limit). Lets a 403 for a rate limit be told apart from a refused token.
    pub rate_limited: bool,
}

fn rate_limit_spent(resp: &http::Response) -> bool {
    resp.header("X-RateLimit-Remaining")
        .is_some_and(|v| v.trim() == "0")
        || resp.header("Retry-After").is_some()
}

fn content_length(resp: &http::Response) -> Option<u64> {
    resp.header("Content-Length")
        .and_then(|v| v.trim().parse::<u64>().ok())
}

/// GET `start` with `headers`, following redirects by hand like `fetch_capped` (`allow` sees
/// every hop first). Returns the final status, its `ETag` and body: 304 comes back with an empty
/// body, 4xx/5xx with their (capped) body. Only transport failures and refused hops are `Err`.
/// The `Authorization` header is never sent once a hop leaves the first origin.
pub fn fetch_conditional(
    start: &str,
    headers: &[(&str, String)],
    allow: UrlCheck<'_>,
    max_bytes: u64,
) -> Result<FetchResponse, String> {
    allow(start)?;
    let origin = |u: &str| url::Url::parse(u).ok().map(|p| p.origin());
    let first_origin = origin(start).ok_or_else(|| format!("Invalid URL '{start}'"))?;
    let mut url = start.to_string();
    let mut same_origin = true;
    for _ in 0..=MAX_REDIRECTS {
        same_origin = same_origin && origin(&url).as_ref() == Some(&first_origin);
        let hop_headers: Vec<(&str, String)> = headers
            .iter()
            .filter(|(name, _)| same_origin || !name.eq_ignore_ascii_case("authorization"))
            .cloned()
            .collect();
        let resp = http::get(&url, &hop_headers).map_err(|e| format!("Request failed: {e}"))?;
        let status = resp.status;
        if status == 304 {
            return Ok(FetchResponse {
                status,
                etag: resp.header("ETag"),
                body: Vec::new(),
                rate_limited: false,
            });
        }
        match next_hop(&url, status, resp.header("Location").as_deref(), allow)? {
            Some(next) => url = next,
            None => return read_response(status, resp, max_bytes),
        }
    }
    Err(format!(
        "Request failed: more than {MAX_REDIRECTS} redirects"
    ))
}

fn read_response(
    status: u16,
    resp: http::Response,
    max_bytes: u64,
) -> Result<FetchResponse, String> {
    let etag = resp.header("ETag");
    let rate_limited = rate_limit_spent(&resp);
    let declared = content_length(&resp);
    let body = cap_reader(declared, resp, max_bytes)?;
    Ok(FetchResponse {
        status,
        etag,
        body,
        rate_limited,
    })
}

/// Tries `go(direct)` through Windows' proxy settings (`false`) and directly (`true`): a browser
/// follows those settings, so the site can open there while a direct connection times out, and a
/// proxy that is set but gone must not stop a direct connection that works. `direct_first`
/// remembers the route that answered, so later requests don't wait for the other one again.
fn either_route<T>(
    direct_first: &AtomicBool,
    go: impl Fn(bool) -> Result<T, String>,
) -> Result<T, String> {
    let first = direct_first.load(Ordering::Relaxed);
    let a = match go(first) {
        Ok(r) => return Ok(r),
        Err(e) => e,
    };
    match go(!first) {
        Ok(r) => {
            direct_first.store(!first, Ordering::Relaxed);
            Ok(r)
        }
        Err(b) if a == b => Err(a),
        Err(b) => {
            let (proxy, direct) = if first { (b, a) } else { (a, b) };
            Err(format!(
                "with Windows' proxy settings: {proxy}; directly: {direct}"
            ))
        }
    }
}

/// One GET over WinHTTP (Schannel TLS, the Windows certificate store) with automatic
/// redirects and cookies off, so the callers above see and check every hop.
#[cfg(windows)]
mod http {
    use super::{either_route, CONNECT_TIMEOUT, READ_TIMEOUT};
    use std::ffi::c_void;
    use std::io::Read;
    use std::sync::atomic::AtomicBool;
    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinHttp::*;

    struct Handle(*mut c_void);

    impl Handle {
        fn new(h: *mut c_void) -> Result<Handle, String> {
            if h.is_null() {
                Err(win_error(&windows::core::Error::from_thread()))
            } else {
                Ok(Handle(h))
            }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle came from WinHTTP and is closed once.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }

    /// A response with its headers read; the body is read through `Read`.
    pub(super) struct Response {
        pub status: u16,
        // Fields drop in order: the request before its connection and session.
        request: Handle,
        _connect: Handle,
        _session: Handle,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn win_error(e: &windows::core::Error) -> String {
        let code = e.code().0 as u32 & 0xFFFF;
        let what = match code {
            12002 => "the server timed out",
            12007 => "the server name could not be resolved",
            12029 => "could not connect to the server",
            12030 => "the connection was closed",
            12152 => "the server sent an invalid response",
            12175 => "the secure connection failed",
            _ => "",
        };
        let msg = e.message();
        let text = if what.is_empty() { msg.trim() } else { what };
        if text.is_empty() {
            format!("WinHTTP error {code}")
        } else {
            format!("{text} (WinHTTP error {code})")
        }
    }

    /// GET `url` (http or https) with `headers`; a `User-Agent` among them becomes the agent.
    pub(super) fn get(url: &str, headers: &[(&str, String)]) -> Result<Response, String> {
        static DIRECT_FIRST: AtomicBool = AtomicBool::new(false);
        // Plain http only ever goes to this machine, which no proxy stands in front of.
        if !url.starts_with("https://") {
            return request(url, headers, WINHTTP_ACCESS_TYPE_NO_PROXY);
        }
        either_route(&DIRECT_FIRST, |direct| {
            if direct {
                return request(url, headers, WINHTTP_ACCESS_TYPE_NO_PROXY);
            }
            let resp = request(url, headers, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY)?;
            if resp.status == 407 {
                return Err("the proxy asks for a sign-in (HTTP 407)".to_string());
            }
            Ok(resp)
        })
    }

    fn request(
        url: &str,
        headers: &[(&str, String)],
        access: WINHTTP_ACCESS_TYPE,
    ) -> Result<Response, String> {
        let parsed = url::Url::parse(url).map_err(|e| format!("Invalid URL '{url}': {e}"))?;
        let secure = match parsed.scheme() {
            "https" => true,
            "http" => false,
            s => return Err(format!("Unsupported URL scheme '{s}'")),
        };
        let host = parsed
            .host_str()
            .ok_or_else(|| format!("URL without a host: '{url}'"))?
            .trim_start_matches('[')
            .trim_end_matches(']');
        let port = parsed
            .port_or_known_default()
            .ok_or_else(|| format!("URL without a port: '{url}'"))?;
        let target = &parsed[url::Position::BeforePath..url::Position::AfterQuery];
        if headers
            .iter()
            .any(|(n, v)| n.contains(['\r', '\n', ':']) || v.contains(['\r', '\n']))
        {
            return Err("Invalid request header".to_string());
        }
        let agent = headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case("user-agent"))
            .map(|(_, v)| wide(v));
        let ms = |d: std::time::Duration| d.as_millis() as i32;
        // SAFETY: every pointer passed below outlives its call, and every handle is checked
        // for null before use and closed by `Handle`.
        unsafe {
            let session = Handle::new(WinHttpOpen(
                agent
                    .as_ref()
                    .map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
                access,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ))?;
            WinHttpSetTimeouts(
                session.0,
                ms(CONNECT_TIMEOUT),
                ms(CONNECT_TIMEOUT),
                ms(READ_TIMEOUT),
                ms(READ_TIMEOUT),
            )
            .map_err(|e| win_error(&e))?;
            // IPv4 soon after an IPv6 address that does not answer, as browsers do. An older
            // Windows without the option goes on as before.
            let _ = WinHttpSetOption(
                Some(session.0.cast_const()),
                WINHTTP_OPTION_IPV6_FAST_FALLBACK,
                Some(&1u32.to_ne_bytes()),
            );
            let whost = wide(host);
            let connect = Handle::new(WinHttpConnect(session.0, PCWSTR(whost.as_ptr()), port, 0))?;
            let wtarget = wide(target);
            let wverb = wide("GET");
            let request = Handle::new(WinHttpOpenRequest(
                connect.0,
                PCWSTR(wverb.as_ptr()),
                PCWSTR(wtarget.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                if secure {
                    WINHTTP_FLAG_SECURE
                } else {
                    WINHTTP_OPEN_REQUEST_FLAGS(0)
                },
            ))?;
            let off = (WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES).to_ne_bytes();
            WinHttpSetOption(
                Some(request.0.cast_const()),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&off),
            )
            .map_err(|e| win_error(&e))?;
            for (name, value) in headers {
                if name.eq_ignore_ascii_case("user-agent") {
                    continue;
                }
                let line: Vec<u16> = format!("{name}: {value}").encode_utf16().collect();
                WinHttpAddRequestHeaders(
                    request.0,
                    &line,
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                )
                .map_err(|e| win_error(&e))?;
            }
            WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| win_error(&e))?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| win_error(&e))?;
            let mut resp = Response {
                status: 0,
                request,
                _connect: connect,
                _session: session,
            };
            resp.status = resp
                .query(WINHTTP_QUERY_STATUS_CODE, None)
                .and_then(|s| s.trim().parse().ok())
                .ok_or("The server sent no status code")?;
            Ok(resp)
        }
    }

    impl Response {
        /// The first `name` header, if the response has one.
        pub fn header(&self, name: &str) -> Option<String> {
            self.query(WINHTTP_QUERY_CUSTOM, Some(name))
        }

        fn query(&self, level: u32, name: Option<&str>) -> Option<String> {
            let wname = name.map(wide);
            let pname = wname
                .as_ref()
                .map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
            let mut bytes = 0u32;
            // SAFETY: the first call only asks for the size; the second gets a buffer that big.
            unsafe {
                let _ = WinHttpQueryHeaders(
                    self.request.0,
                    level,
                    pname,
                    None,
                    &mut bytes,
                    std::ptr::null_mut(),
                );
                if bytes == 0 {
                    return None;
                }
                let mut buf = vec![0u16; bytes as usize / 2 + 1];
                bytes = (buf.len() * 2) as u32;
                WinHttpQueryHeaders(
                    self.request.0,
                    level,
                    pname,
                    Some(buf.as_mut_ptr().cast()),
                    &mut bytes,
                    std::ptr::null_mut(),
                )
                .ok()?;
                Some(String::from_utf16_lossy(&buf[..bytes as usize / 2]))
            }
        }
    }

    impl Read for Response {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let mut got = 0u32;
            let want = buf.len().min(u32::MAX as usize) as u32;
            // SAFETY: `buf` has room for `want` bytes.
            unsafe { WinHttpReadData(self.request.0, buf.as_mut_ptr().cast(), want, &mut got) }
                .map_err(|e| std::io::Error::other(win_error(&e)))?;
            Ok(got as usize)
        }
    }
}

#[cfg(not(windows))]
mod http {
    pub(super) struct Response {
        pub status: u16,
    }
    impl Response {
        pub fn header(&self, _: &str) -> Option<String> {
            None
        }
    }
    impl std::io::Read for Response {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Ok(0)
        }
    }
    pub(super) fn get(_: &str, _: &[(&str, String)]) -> Result<Response, String> {
        Err("Downloads need Windows (WinHTTP)".to_string())
    }
}

/// Audits a downloaded zip archive for path safety, schemas, and dangerous Lua functions
fn audit_remote_archive_safety(zip_path: &Path) -> Result<Value, String> {
    let file =
        fs::File::open(zip_path).map_err(|e| format!("Failed to open downloaded zip: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip archive: {e}"))?;

    let mut has_qm_toml = false;
    let mut has_mod_json = false;
    let suspicious_paths: Vec<String> = Vec::new();
    let mut detected_capabilities = Vec::new();

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Zip entry read error: {e}"))?;
        let name = entry.name().to_string();
        let normalized = name.replace('\\', "/");

        // 1. Zip-slip & reserved names check
        // A `..` folder climbs out of the mod; two dots inside a name (`a..b.txt`) do not.
        if normalized.split('/').any(|seg| seg == "..")
            || normalized.starts_with('/')
            || normalized.contains(':')
        {
            return Err(format!(
                "Rejected archive containing malicious path traversal: '{name}'"
            ));
        }
        for segment in normalized.split('/') {
            let seg_upper = segment.to_ascii_uppercase();
            if matches!(
                seg_upper.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "LPT1"
            ) {
                return Err(format!(
                    "Rejected archive containing reserved Windows filename: '{name}'"
                ));
            }
        }

        let base = normalized.rsplit('/').next().unwrap_or_default();
        if base == "qm.toml" {
            has_qm_toml = true;
        }
        if base == "mod.json" {
            has_mod_json = true;
        }

        // 2. Scan Lua files for dangerous capabilities
        if normalized.ends_with(".lua") && entry.size() < 2 * 1024 * 1024 {
            let mut lua_content = String::new();
            if entry.read_to_string(&mut lua_content).is_ok() {
                let findings = SecurityScanReport::scan_source(&name, &lua_content);
                for f in findings {
                    let cap_str = format!("{}: {}", f.capability.label(), f.snippet);
                    if !detected_capabilities.contains(&cap_str) {
                        detected_capabilities.push(cap_str);
                    }
                }
            }
        }
    }

    if !has_qm_toml && !has_mod_json {
        return Err(
            "Archive does not contain required 'qm.toml' or 'mod.json' mod manifest".to_string(),
        );
    }

    let is_clean = detected_capabilities.is_empty();

    Ok(json!({
        "safe_paths": suspicious_paths.is_empty(),
        "has_qm_toml": has_qm_toml,
        "has_mod_json": has_mod_json,
        "is_safe": is_clean,
        "capabilities_detected": detected_capabilities,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn https_github_only(u: &str) -> Result<(), String> {
        let ok = url::Url::parse(u)
            .is_ok_and(|p| p.scheme() == "https" && p.host_str() == Some("github.com"));
        if ok {
            Ok(())
        } else {
            Err(format!("not allowed: {u}"))
        }
    }

    /// The kept name never carries a path: a backslash, a fragment or `..` in the URL falls
    /// back to the fixed name.
    #[test]
    fn a_download_is_kept_under_a_plain_name() {
        let base = "https://github.com/a/b/releases/download/v1";
        assert_eq!(
            download_file_name(&format!("{base}/Example-Mod_1.2.zip?x=1")),
            "Example-Mod_1.2.zip"
        );
        for bad in [
            "/real.zip#/..\\..\\..\\evil.zip",
            "/..\\..\\evil.zip",
            "/a..zip",
            "/.zip",
            "/name:stream.zip",
            "/caf\u{e9}.zip",
            "/mod.rar",
            "/",
        ] {
            let name = download_file_name(&format!("{base}{bad}"));
            let safe = name.ends_with(".zip")
                && !name.contains("..")
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
            assert!(safe, "{bad}: {name}");
        }
        let paths =
            QuarterMasterPaths::resolve(Some(std::env::temp_dir().join("qm-dl-test").as_path()));
        let deny = |_: &str| -> Result<(), String> { Err("no".into()) };
        let err =
            download_to_temp(&paths, "http://127.0.0.1.example.com/x.zip", 10, &deny).unwrap_err();
        assert!(err.contains("HTTPS"), "{err}");
    }

    #[test]
    fn cap_reader_rejects_declared_length_over_limit() {
        let err = cap_reader(Some(11), &b"tiny"[..], 10).unwrap_err();
        assert!(err.contains("size limit"), "{err}");
    }

    #[test]
    fn cap_reader_rejects_body_of_max_plus_one() {
        assert_eq!(cap_reader(None, &[7u8; 10][..], 10).unwrap().len(), 10);
        let err = cap_reader(None, &[7u8; 11][..], 10).unwrap_err();
        assert!(err.contains("size limit"), "{err}");
        // A lying Content-Length does not lift the cap.
        assert!(cap_reader(Some(1), &[7u8; 11][..], 10).is_err());
    }

    #[test]
    fn next_hop_checks_every_redirect_target() {
        let a = &https_github_only;
        assert_eq!(
            next_hop("https://github.com/a", 200, None, a).unwrap(),
            None
        );
        assert_eq!(
            next_hop("https://github.com/o/r/x", 302, Some("/o/r/y"), a).unwrap(),
            Some("https://github.com/o/r/y".to_string())
        );
        assert!(next_hop("https://github.com/a", 302, Some("http://github.com/a"), a).is_err());
        assert!(next_hop(
            "https://github.com/a",
            301,
            Some("https://evil.example/a"),
            a
        )
        .is_err());
        assert!(next_hop("https://github.com/a", 302, None, a).is_err());
    }

    #[test]
    fn fetch_capped_refuses_redirect_to_disallowed_host_before_requesting_it() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
                line.clear();
            }
            let mut s = stream;
            s.write_all(
                b"HTTP/1.1 302 Found\r\nLocation: https://evil.example/payload.zip\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        });
        let start = format!("http://127.0.0.1:{port}/mod.zip");
        let local = start.clone();
        let seen = std::sync::Mutex::new(Vec::new());
        let allow = |u: &str| {
            seen.lock().unwrap().push(u.to_string());
            if u == local {
                Ok(())
            } else {
                Err(format!("not allowed: {u}"))
            }
        };
        let err = fetch_capped(&start, USER_AGENT, &allow, 1024).unwrap_err();
        server.join().unwrap();
        assert_eq!(err, "not allowed: https://evil.example/payload.zip");
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_failed_route_falls_back_to_the_other_and_is_remembered() {
        let direct_first = AtomicBool::new(false);
        let tried = std::sync::Mutex::new(Vec::new());
        let go = |works: Option<bool>| {
            tried.lock().unwrap().clear();
            either_route(&direct_first, |direct| {
                tried.lock().unwrap().push(direct);
                match works {
                    Some(w) if w == direct => Ok(direct),
                    _ => Err(format!("failed {direct}")),
                }
            })
        };
        // The proxy settings answer: no second request.
        assert_eq!(go(Some(false)), Ok(false));
        assert_eq!(*tried.lock().unwrap(), [false]);
        // A proxy that is gone: the direct route answers, and is the first one from then on.
        assert_eq!(go(Some(true)), Ok(true));
        assert_eq!(*tried.lock().unwrap(), [false, true]);
        assert_eq!(go(Some(true)), Ok(true));
        assert_eq!(*tried.lock().unwrap(), [true]);
        // Neither: both reasons, each under its own route, and nothing remembered.
        assert_eq!(
            go(None).unwrap_err(),
            "with Windows' proxy settings: failed false; directly: failed true"
        );
        assert!(direct_first.load(Ordering::Relaxed));
        // A proxy switched on while the launcher runs.
        assert_eq!(go(Some(false)), Ok(false));
        assert!(!direct_first.load(Ordering::Relaxed));
        // The same reason twice is said once.
        let same = either_route(&direct_first, |_| Err::<(), _>("timed out".to_string()));
        assert_eq!(same.unwrap_err(), "timed out");
    }

    /// Serves `responses` in order, one per connection, and returns each request head.
    fn serve_in_order(responses: Vec<String>) -> (u16, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut heads = Vec::new();
            for body in responses {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
                    head.push_str(&line);
                    line.clear();
                }
                heads.push(head);
                let mut s = stream;
                s.write_all(body.as_bytes()).unwrap();
            }
            heads
        });
        (port, server)
    }

    #[test]
    fn fetch_capped_follows_allowed_redirects_and_caps_the_read_body() {
        let (port, server) =
            serve_in_order(vec![
            "HTTP/1.1 302 Found\r\nLocation: /b\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_string(),
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello".to_string(),
            // No Content-Length: the cap is enforced while reading.
            format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{}", "x".repeat(11)),
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
        ]);
        let base = format!("http://127.0.0.1:{port}");
        let any = |_: &str| Ok(());
        let body = fetch_capped(&format!("{base}/a"), USER_AGENT, &any, 10).unwrap();
        assert_eq!(body, b"hello");
        let err = fetch_capped(&format!("{base}/c"), USER_AGENT, &any, 10).unwrap_err();
        assert!(err.contains("size limit"), "{err}");
        let err = fetch_capped(&format!("{base}/d"), USER_AGENT, &any, 10).unwrap_err();
        assert!(err.starts_with("Download request failed"), "{err}");
        let heads = server.join().unwrap();
        assert!(heads[1].starts_with("GET /b "), "{}", heads[1]);
        assert!(
            heads[0].contains(&format!("User-Agent: {USER_AGENT}")),
            "{}",
            heads[0]
        );
    }

    #[test]
    fn fetch_conditional_returns_304_and_status_codes() {
        let resp = |status: &str, extra: &str, body: &str| {
            format!(
                "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        };
        let (port, server) = serve_in_order(vec![
            resp("304 Not Modified", "ETag: \"e1\"\r\n", ""),
            resp("429 Too Many Requests", "", "slow down"),
            resp("404 Not Found", "", "{}"),
            resp("200 OK", "ETag: \"e2\"\r\n", "{\"tag_name\":\"v1\"}"),
        ]);
        let base = format!("http://127.0.0.1:{port}");
        let allow = |u: &str| {
            if u.starts_with(&base) {
                Ok(())
            } else {
                Err(format!("not allowed: {u}"))
            }
        };
        let headers = [("If-None-Match", "\"e1\"".to_string())];
        let r = fetch_conditional(&format!("{base}/a"), &headers, &allow, 1024).unwrap();
        assert_eq!((r.status, r.etag.as_deref()), (304, Some("\"e1\"")));
        assert!(r.body.is_empty());
        let r = fetch_conditional(&format!("{base}/b"), &[], &allow, 1024).unwrap();
        assert_eq!((r.status, r.body.as_slice()), (429, &b"slow down"[..]));
        let r = fetch_conditional(&format!("{base}/c"), &[], &allow, 1024).unwrap();
        assert_eq!(r.status, 404);
        let r = fetch_conditional(&format!("{base}/d"), &[], &allow, 1024).unwrap();
        assert_eq!((r.status, r.etag.as_deref()), (200, Some("\"e2\"")));
        assert_eq!(r.body, b"{\"tag_name\":\"v1\"}");
        let heads = server.join().unwrap();
        assert!(
            heads[0]
                .to_ascii_lowercase()
                .contains("if-none-match: \"e1\""),
            "{}",
            heads[0]
        );
        // A refused start URL is an error before any request.
        assert!(fetch_conditional("https://evil.example/", &[], &allow, 1024).is_err());
        // A transport failure is an error.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = format!("http://127.0.0.1:{}/x", closed.local_addr().unwrap().port());
        drop(closed);
        let any = |_: &str| Ok(());
        assert!(fetch_conditional(&dead, &[], &any, 1024).is_err());
    }

    #[test]
    fn test_audit_rejects_zip_slip() {
        let temp_dir = tempfile::tempdir().unwrap();
        let zip_path = temp_dir.path().join("evil.zip");

        {
            let file = fs::File::create(&zip_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options: zip::write::FileOptions<()> = zip::write::FileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file("../evil.exe", options).unwrap();
            use std::io::Write;
            zip.write_all(b"malicious").unwrap();
            zip.finish().unwrap();
        }

        let res = audit_remote_archive_safety(&zip_path);
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("path traversal"));
    }

    #[test]
    fn audit_accepts_two_dots_inside_a_file_name() {
        let temp_dir = tempfile::tempdir().unwrap();
        let zip_path = temp_dir.path().join("fine.zip");
        {
            let file = fs::File::create(&zip_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options: zip::write::FileOptions<()> = zip::write::FileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            use std::io::Write;
            zip.start_file("Mod/qm.toml", options).unwrap();
            zip.write_all(b"[manifest]\nversion = \"1.0.0\"\n").unwrap();
            zip.start_file("Mod/notes/v1..v2.txt", options).unwrap();
            zip.write_all(b"notes").unwrap();
            zip.finish().unwrap();
        }
        assert!(audit_remote_archive_safety(&zip_path).is_ok());
    }
}
