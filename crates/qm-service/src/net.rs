//! Network policy: https only; the mod index on `gamiseus.github.io` (its `/api/` path only);
//! github.com and its release asset hosts for downloads and the latest-release redirect; a
//! 512 MiB download cap. The GitHub REST API is never called. `NetPolicy` lets tests swap in a
//! local server.
use crate::error::{ErrorKind, QmError, QmResult};
use std::sync::Arc;

pub const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

/// The ed25519 public key QuarterMaster's own update zips are signed with (`qm release-sign`).
/// Its private key is kept outside every repository.
/// Hex: 47bb776f2f2e28a324ad56800eff36a90c749f8256e38ad6c1550fa1daa77230.
pub const RELEASE_PUBLIC_KEY: [u8; 32] = [
    0x47, 0xbb, 0x77, 0x6f, 0x2f, 0x2e, 0x28, 0xa3, 0x24, 0xad, 0x56, 0x80, 0x0e, 0xff, 0x36, 0xa9,
    0x0c, 0x74, 0x9f, 0x82, 0x56, 0xe3, 0x8a, 0xd6, 0xc1, 0x55, 0x0f, 0xa1, 0xda, 0xa7, 0x72, 0x30,
];

/// The mod index. Compiled in and not configurable, so a settings edit cannot point the
/// launcher at another index.
pub const INDEX_URL: &str = "https://gamiseus.github.io/api/v1/index.json";
const INDEX_HOST: &str = "gamiseus.github.io";
const INDEX_PATH_PREFIX: &str = "/api/";

const ALLOWED_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "codeload.github.com",
];

pub(crate) const MSG_NOT_ALLOWED: &str =
    "Downloads are only allowed over https from GitHub release hosts.";
const MSG_INDEX_NOT_ALLOWED: &str =
    "The mod index is only read over https from gamiseus.github.io/api/.";

/// Checks one URL (a start URL or a redirect hop) before it is requested.
pub type AllowFn = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

/// Where the index and github.com live, and which URLs every hop may reach. Not a specta type.
#[derive(Clone)]
pub struct NetPolicy {
    /// The mod index URL (`INDEX_URL` in production).
    pub index_url: String,
    pub allow_index: AllowFn,
    /// Base of `/<owner>/<repo>/releases/latest`, without a trailing slash.
    pub github_base: String,
    /// Downloads and the github.com release redirect.
    pub allow_download: AllowFn,
    /// Verifies the launcher update's `<zip>.sig` (`RELEASE_PUBLIC_KEY` in production).
    pub release_key: [u8; 32],
}

impl NetPolicy {
    pub fn production() -> Self {
        Self {
            index_url: INDEX_URL.to_string(),
            allow_index: Arc::new(|u: &str| as_hop_result(check_index_url(u), u)),
            github_base: "https://github.com".to_string(),
            allow_download: Arc::new(|u: &str| as_hop_result(check_download_url(u), u)),
            release_key: RELEASE_PUBLIC_KEY,
        }
    }

    /// Refuses every URL (tests that must never reach the network).
    pub fn deny_all() -> Self {
        let deny: AllowFn = Arc::new(|u: &str| Err(format!("Network access is disabled ({u})")));
        Self {
            index_url: INDEX_URL.to_string(),
            allow_index: deny.clone(),
            github_base: "https://github.com".to_string(),
            allow_download: deny,
            release_key: RELEASE_PUBLIC_KEY,
        }
    }
}

fn as_hop_result(r: QmResult<()>, url: &str) -> Result<(), String> {
    r.map_err(|e| format!("{} ({url})", e.message))
}

/// `InvalidInput` unless `url` is `https://gamiseus.github.io/api/...`.
pub fn check_index_url(url: &str) -> QmResult<()> {
    let reject = || {
        QmError::new(ErrorKind::InvalidInput, MSG_INDEX_NOT_ALLOWED).with_details(url.to_string())
    };
    let host = https_host(url).ok_or_else(reject)?;
    if host != INDEX_HOST {
        return Err(reject());
    }
    let path = url.trim()["https://".len() + host.len()..]
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    // No dot segments: `/api/../` must not reach the rest of the site.
    if path.starts_with(INDEX_PATH_PREFIX)
        && !path
            .split('/')
            .any(|seg| seg == ".." || seg == "." || seg.contains('%'))
    {
        Ok(())
    } else {
        Err(reject())
    }
}

/// `InvalidInput` unless `url` is `https://<allowed host>/...` with no userinfo or port.
pub fn check_download_url(url: &str) -> QmResult<()> {
    let reject =
        || QmError::new(ErrorKind::InvalidInput, MSG_NOT_ALLOWED).with_details(url.to_string());
    match https_host(url) {
        Some(h) if ALLOWED_HOSTS.contains(&h.as_str()) => Ok(()),
        _ => Err(reject()),
    }
}

/// The lowercase host of an `https://` URL without userinfo or port; `None` otherwise.
fn https_host(url: &str) -> Option<String> {
    let url = url.trim();
    let scheme_len = "https://".len();
    if !url
        .get(..scheme_len)
        .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
    {
        return None;
    }
    let authority = url[scheme_len..]
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    // Userinfo (`user@host`) and explicit ports are never needed.
    if authority.is_empty() || authority.contains(['@', ':', '\\']) {
        return None;
    }
    Some(authority.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_host_allowed_only_for_api_path() {
        assert!(check_index_url(INDEX_URL).is_ok());
        assert!(check_index_url("https://gamiseus.github.io/api/v1/launcher.json").is_ok());
        for bad in [
            "https://gamiseus.github.io/",
            "https://gamiseus.github.io/mods/x/",
            "https://gamiseus.github.io/api/../mods/",
            "https://gamiseus.github.io/api/%2e%2e/x",
            "http://gamiseus.github.io/api/v1/index.json",
            "https://gamiseus.github.io:443/api/v1/index.json",
            "https://evil.github.io/api/v1/index.json",
            "https://api.github.com/repos/a/b/releases/latest",
        ] {
            assert!(check_index_url(bad).is_err(), "{bad}");
        }
        // The index host is not a download host, and the API host is neither.
        assert!(check_download_url("https://gamiseus.github.io/api/v1/index.json").is_err());
        assert!(check_download_url("https://api.github.com/repos/a/b/releases/latest").is_err());
        assert!(check_download_url("https://github.com/a/b/releases/latest").is_ok());
    }
}
