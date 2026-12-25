//! The mod index served at `https://gamiseus.github.io/api/v1/index.json` (spec 8.3). The site
//! builder writes it and the launcher reads it, both through these types.
use serde::{Deserialize, Serialize};

pub const INDEX_SCHEMA_VERSION: u32 = 1;

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct IndexFile {
    pub schema_version: u32,
    pub generated_at: String,
    pub mods: Vec<IndexEntry>,
}

/// How a mod got into the index: a pull request to the registry, or the GitHub topic.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Listing {
    Registered,
    #[default]
    Discovered,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexEntry {
    /// The mod id from its `qm.toml`.
    pub id: String,
    pub name: String,
    /// `owner/name` on GitHub, as the `[publish]` table states it.
    pub repository: String,
    pub authors: Vec<String>,
    /// One line for lists.
    pub summary: String,
    pub topics: Vec<String>,
    pub license: Option<String>,
    pub latest_version: String,
    /// The release tag the version came from.
    pub release_tag: String,
    pub released_at: String,
    pub asset_name: String,
    /// The release asset, on a GitHub release host.
    pub download_url: String,
    /// Lowercase hex SHA-256 of the asset; installs are refused when the download differs.
    pub sha256: String,
    pub size_bytes: u64,
    /// The mod's page on the site.
    pub page_url: String,
    pub listing: Listing,
    /// The release's `min_qm`: the QuarterMaster it needs, when it names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_qm: Option<String>,
    /// The release's `qm_features`: QuarterMaster features it needs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub qm_features: Vec<String>,
    /// Other releases a player can pick instead of this one, newest first: the repository's
    /// recent releases, betas (GitHub prereleases) included, each scanned and hashed like the
    /// latest. Indexes written before this field have none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<IndexVersion>,
}

/// One more release of a mod (`IndexEntry::versions`).
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexVersion {
    pub version: String,
    pub release_tag: String,
    pub released_at: String,
    /// The release is marked as a prerelease on GitHub: a beta.
    pub prerelease: bool,
    pub asset_name: String,
    pub download_url: String,
    /// Lowercase hex SHA-256 of the asset; installs are refused when the download differs.
    pub sha256: String,
    pub size_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_qm: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub qm_features: Vec<String>,
    /// The site builder version whose safety scan passed it. A later builder scans it again.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scanned_with: String,
    /// The scan's findings it was listed with only because the repository is allowed them
    /// (`allow` in the registry): taken away again if the allowance is.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub allowed_findings: Vec<String>,
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl IndexFile {
    /// Parses and checks an index: a known schema, and every entry with an id, a download URL
    /// and a 64-character hex SHA-256. A listed version without a download URL or a checksum
    /// is dropped, not an error: the entry's own release still installs.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut f: IndexFile = serde_json::from_slice(bytes)
            .map_err(|e| format!("The mod index is not valid JSON: {e}"))?;
        if f.schema_version != INDEX_SCHEMA_VERSION {
            return Err(format!("Unknown mod index schema {}.", f.schema_version));
        }
        for m in &mut f.mods {
            if m.id.is_empty() || m.download_url.is_empty() || !is_sha256_hex(&m.sha256) {
                return Err(format!("The mod index entry '{}' is incomplete.", m.id));
            }
            m.versions.retain(|v| {
                !v.version.is_empty() && !v.download_url.is_empty() && is_sha256_hex(&v.sha256)
            });
        }
        Ok(f)
    }

    pub fn find(&self, id: &str) -> Option<&IndexEntry> {
        self.mods.iter().find(|m| m.id == id)
    }
}
