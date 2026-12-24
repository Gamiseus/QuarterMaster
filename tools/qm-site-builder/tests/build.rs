//! The publishing rule and the site, against recorded fixtures.
use qm_schema::Listing;
use qm_site_builder::source::{FixtureSource, Registry, RegistryEntry};
use qm_site_builder::{build, check_registration, site, wiki};
use serde_json::json;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const SITE: &str = "https://gamiseus.github.io";
const NOW: &str = "2026-11-06T12:00:00Z";

/// A fixture tree in its own folder under the test target directory.
struct Fx {
    root: PathBuf,
    topic: Vec<String>,
}

impl Fx {
    fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("qmsb")
            .join(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self {
            root,
            topic: Vec::new(),
        }
    }

    fn put(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn repo(&mut self, full: &str, topics: &[&str], fork: bool) {
        if topics.contains(&"quartermaster-mod") {
            self.topic.push(full.to_string());
            self.put("topic.json", &serde_json::to_string(&self.topic).unwrap());
        }
        let info = json!({ "full_name": full, "description": "A test repository.", "default_branch": "main",
            "topics": topics, "license": "MIT", "fork": fork });
        self.put(&format!("repos/{full}/repo.json"), &info.to_string());
    }

    /// A mod folder: `mod.json`, and a `qm.toml` whose `[publish]` names `publishes`.
    fn mod_dir(&self, full: &str, dir: &str, id: &str, publishes: Option<&str>) {
        let prefix = if dir.is_empty() {
            format!("repos/{full}/files/")
        } else {
            format!("repos/{full}/files/{dir}/")
        };
        self.put(&format!("{prefix}mod.json"), &json!({ "id": id, "name": format!("Mod {id}"), "version": "1.0.0", "description": format!("The {id} mod.") }).to_string());
        let publish = publishes
            .map(|r| format!("\n[publish]\nrepository = \"{r}\"\n"))
            .unwrap_or_default();
        self.put(
            &format!("{prefix}qm.toml"),
            &format!("[manifest]\nversion = \"1.0.0\"\n{publish}"),
        );
        self.put(
            &format!("{prefix}README.md"),
            &format!("# {id}\n\nSee ![shot](shot.png).\n"),
        );
    }

    /// The latest release: one asset per `(name, [mod ids])`.
    fn release(&self, full: &str, tag: &str, at: &str, assets: &[(&str, &[&str])]) {
        let assets: Vec<_> = assets
            .iter()
            .map(|(n, ids)| json!({ "name": n, "mods": ids.iter().map(|i| json!({ "id": i, "name": format!("Mod {i}"), "version": "1.0.0" })).collect::<Vec<_>>() }))
            .collect();
        self.put(
            &format!("repos/{full}/release.json"),
            &json!({ "tag": tag, "published_at": at, "assets": assets }).to_string(),
        );
    }

    fn src(&self) -> FixtureSource {
        FixtureSource::new(&self.root)
    }
}

fn registry(repos: &[&str]) -> Registry {
    repos
        .iter()
        .map(|r| {
            (
                r.to_ascii_lowercase(),
                RegistryEntry {
                    repository: r.to_string(),
                    ..Default::default()
                },
            )
        })
        .collect()
}

fn none() -> BTreeSet<String> {
    BTreeSet::new()
}

fn ids(b: &qm_site_builder::Build) -> Vec<String> {
    b.index.mods.iter().map(|m| m.id.clone()).collect()
}

fn problems_for(b: &qm_site_builder::Build, full: &str) -> String {
    b.reports
        .iter()
        .filter(|r| r.full_name == full)
        .flat_map(|r| r.problems.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn published_mod_is_listed_with_hash_and_page() {
    let mut fx = Fx::new("listed");
    fx.repo("alice/guns", &["quartermaster-mod", "weapons"], false);
    fx.mod_dir("alice/guns", "Guns/1.0.0", "guns", Some("alice/guns"));
    fx.release(
        "alice/guns",
        "v1.0.0",
        "2026-11-01T00:00:00Z",
        &[("guns.zip", &["guns"])],
    );
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    assert_eq!(ids(&b), ["guns"]);
    let e = &b.index.mods[0];
    assert_eq!(e.listing, Listing::Discovered);
    assert_eq!(e.topics, ["weapons"]);
    assert_eq!(e.page_url, "https://gamiseus.github.io/mods/guns/");
    assert_eq!(e.sha256.len(), 64);
    assert_eq!(e.summary, "The guns mod.");
    assert!(
        b.pages[0]
            .readme_html
            .contains("https://raw.githubusercontent.com/alice/guns/main/Guns/1.0.0/shot.png"),
        "{}",
        b.pages[0].readme_html
    );
}

/// A mod with no README of its own shows the repository's, whose pictures are beside that file.
#[test]
fn the_repository_readme_keeps_its_own_links() {
    let mut fx = Fx::new("root-readme");
    fx.repo("alice/guns", &["quartermaster-mod"], false);
    fx.mod_dir("alice/guns", "Guns", "guns", Some("alice/guns"));
    let files = "repos/alice/guns/files";
    std::fs::remove_file(fx.root.join(files).join("Guns/README.md")).unwrap();
    fx.put(&format!("{files}/README.md"), "![shot](art/shot.png)\n");
    fx.release(
        "alice/guns",
        "v1.0.0",
        "2026-11-01T00:00:00Z",
        &[("guns.zip", &["guns"])],
    );
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    let html = &b.pages[0].readme_html;
    assert!(
        html.contains("https://raw.githubusercontent.com/alice/guns/main/art/shot.png"),
        "{html}"
    );
}

/// Other releases, newest first: `(tag, published_at, version, prerelease, ids in the asset)`.
fn other_releases(fx: &Fx, full: &str, list: &[(&str, &str, &str, bool, &[&str])]) {
    let rels: Vec<_> = list
        .iter()
        .map(|(tag, at, version, pre, ids)| {
            json!({ "tag": tag, "published_at": at, "prerelease": pre, "assets": [{
                "name": "guns.zip",
                "mods": ids.iter().map(|i| json!({ "id": i, "name": format!("Mod {i}"), "version": version })).collect::<Vec<_>>()
            }] })
        })
        .collect();
    fx.put(
        &format!("repos/{full}/releases.json"),
        &serde_json::to_string(&rels).unwrap(),
    );
}

#[test]
fn other_releases_and_betas_are_listed_as_versions() {
    let mut fx = Fx::new("versions");
    fx.repo("alice/guns", &["quartermaster-mod"], false);
    fx.mod_dir("alice/guns", "", "guns", Some("alice/guns"));
    fx.release(
        "alice/guns",
        "v1.0.0",
        "2026-11-01T00:00:00Z",
        &[("guns.zip", &["guns"])],
    );
    other_releases(
        &fx,
        "alice/guns",
        &[
            (
                "v1.1.0-beta.1",
                "2026-11-03T00:00:00Z",
                "1.1.0-beta.1",
                true,
                &["guns"],
            ),
            // A beta the author forgot to mark: its version says so.
            (
                "v1.1.0-rc.1",
                "2026-11-02T00:00:00Z",
                "1.1.0-rc.1",
                false,
                &["guns"],
            ),
            ("v0.9.0", "2026-10-01T00:00:00Z", "0.9.0", false, &["guns"]),
            // An asset without the mod is no version of it.
            ("v0.8.0", "2026-09-01T00:00:00Z", "0.8.0", false, &["other"]),
        ],
    );
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    let e = &b.index.mods[0];
    assert_eq!(
        e.latest_version, "1.0.0",
        "the latest stays GitHub's latest"
    );
    let got: Vec<(&str, bool)> = e
        .versions
        .iter()
        .map(|v| (v.version.as_str(), v.prerelease))
        .collect();
    assert_eq!(
        got,
        [
            ("1.1.0-beta.1", true),
            ("1.1.0-rc.1", true),
            ("0.9.0", false)
        ]
    );
    for v in &e.versions {
        assert_eq!(v.sha256.len(), 64);
        assert!(
            v.download_url
                .ends_with(&format!("/{}/guns.zip", v.release_tag)),
            "{}",
            v.download_url
        );
    }
    // The index round-trips through the launcher's reader.
    let text = serde_json::to_string(&b.index).unwrap();
    assert_eq!(
        qm_schema::IndexFile::parse(text.as_bytes()).unwrap().mods[0]
            .versions
            .len(),
        3
    );

    // The next build takes the releases it listed from the previous index, without downloading.
    let mut previous = b.index.clone();
    previous.mods[0].versions[2].sha256 = "c".repeat(64);
    let state = qm_site_builder::State {
        owners: None,
        previous: Some(&previous),
    };
    let again =
        qm_site_builder::build_with(&fx.src(), &Registry::new(), &none(), SITE, NOW, &state)
            .unwrap();
    assert_eq!(again.index.mods[0].versions[2].sha256, "c".repeat(64));
}

#[test]
fn fork_with_foreign_publish_is_skipped() {
    let mut fx = Fx::new("fork");
    fx.repo("alice/guns", &["quartermaster-mod"], false);
    fx.mod_dir("alice/guns", "", "guns", Some("alice/guns"));
    fx.release(
        "alice/guns",
        "v1",
        "2026-11-01T00:00:00Z",
        &[("guns.zip", &["guns"])],
    );
    fx.repo("mallory/guns", &["quartermaster-mod"], true);
    fx.mod_dir("mallory/guns", "", "guns", Some("alice/guns"));
    fx.release(
        "mallory/guns",
        "v2",
        "2026-11-02T00:00:00Z",
        &[("guns.zip", &["guns"])],
    );
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    assert_eq!(ids(&b), ["guns"]);
    assert_eq!(b.index.mods[0].repository, "alice/guns");
    assert!(problems_for(&b, "mallory/guns").contains("publishes `alice/guns`, not `mallory/guns`"));
}

#[test]
fn topic_without_publish_is_skipped() {
    let mut fx = Fx::new("nopublish");
    fx.repo("bob/maps", &["quartermaster-mod"], false);
    fx.mod_dir("bob/maps", "", "maps", None);
    fx.release(
        "bob/maps",
        "v1",
        "2026-11-01T00:00:00Z",
        &[("maps.zip", &["maps"])],
    );
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    assert!(b.index.mods.is_empty());
    assert!(problems_for(&b, "bob/maps").contains("No `qm.toml` has a `[publish]` table"));
}

#[test]
fn registered_without_topic_is_listed() {
    let mut fx = Fx::new("registered");
    fx.repo("carol/ui", &[], false);
    fx.mod_dir("carol/ui", "", "ui", Some("carol/ui"));
    fx.release(
        "carol/ui",
        "v1",
        "2026-11-01T00:00:00Z",
        &[("ui.zip", &["ui"])],
    );
    // Not registered and no topic: not even looked at.
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    assert!(b.index.mods.is_empty());
    let b = build(&fx.src(), &registry(&["carol/ui"]), &none(), SITE, NOW).unwrap();
    assert_eq!(ids(&b), ["ui"]);
    assert_eq!(b.index.mods[0].listing, Listing::Registered);
}

#[test]
fn multi_mod_repo_lists_each_mod() {
    let mut fx = Fx::new("multi");
    fx.repo("Gamiseus/MnB-Mods", &["quartermaster-mod"], false);
    fx.mod_dir(
        "Gamiseus/MnB-Mods",
        "GCore/2.0.0",
        "gcore",
        Some("gamiseus/mnb-mods"),
    );
    fx.mod_dir(
        "Gamiseus/MnB-Mods",
        "Medic",
        "medic",
        Some("Gamiseus/MnB-Mods"),
    );
    fx.release(
        "Gamiseus/MnB-Mods",
        "2026.11",
        "2026-11-03T00:00:00Z",
        &[("all.qmpack", &["gcore", "medic"])],
    );
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    assert_eq!(ids(&b), ["gcore", "medic"]);
    assert!(b.index.mods.iter().all(|m| m.asset_name == "all.qmpack"));
}

#[test]
fn asset_id_mismatch_is_skipped() {
    let mut fx = Fx::new("mismatch");
    fx.repo("dave/tanks", &["quartermaster-mod"], false);
    fx.mod_dir("dave/tanks", "", "tanks", Some("dave/tanks"));
    fx.release(
        "dave/tanks",
        "v1",
        "2026-11-01T00:00:00Z",
        &[("tanks.zip", &["planes"])],
    );
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    assert!(b.index.mods.is_empty());
    assert!(problems_for(&b, "dave/tanks")
        .contains("does not hold the mod `tanks` (it holds `planes`)"));
}

#[test]
fn denylisted_repo_is_skipped() {
    let mut fx = Fx::new("deny");
    fx.repo("eve/spam", &["quartermaster-mod"], false);
    fx.mod_dir("eve/spam", "", "spam", Some("eve/spam"));
    fx.release(
        "eve/spam",
        "v1",
        "2026-11-01T00:00:00Z",
        &[("spam.zip", &["spam"])],
    );
    let deny: BTreeSet<String> = ["eve/spam".to_string()].into();
    let b = build(&fx.src(), &registry(&["eve/spam"]), &deny, SITE, NOW).unwrap();
    assert!(b.index.mods.is_empty());
    assert!(problems_for(&b, "eve/spam").contains("denylist"));
}

fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((
                    p.strip_prefix(dir)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                    std::fs::read(&p).unwrap(),
                ));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn site_output_is_deterministic() {
    let mut fx = Fx::new("site");
    fx.repo("alice/guns", &["quartermaster-mod"], false);
    fx.mod_dir("alice/guns", "", "guns", Some("alice/guns"));
    fx.release(
        "alice/guns",
        "v1",
        "2026-11-01T00:00:00Z",
        &[("guns.zip", &["guns"])],
    );
    fx.repo("bob/maps", &["quartermaster-mod"], false);
    fx.mod_dir("bob/maps", "", "maps", Some("bob/maps"));
    fx.release(
        "bob/maps",
        "v3",
        "2026-11-04T00:00:00Z",
        &[("maps.zip", &["maps"])],
    );
    let out = |n: &str| {
        let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
        let dir = fx.root.join(n);
        site::write_site(
            &site::SiteInput {
                index: &b.index,
                pages: &b.pages,
                wiki: None,
                changelog_html: None,
                contributors_html: None,
                version: None,
                site_url: SITE,
            },
            &dir,
            None,
        )
        .unwrap();
        tree(&dir)
    };
    let a = out("out-a");
    let b = out("out-b");
    assert_eq!(a, b);
    let names: Vec<&str> = a.iter().map(|(n, _)| n.as_str()).collect();
    for want in [
        ".nojekyll",
        "api/v1/index.json",
        "index.html",
        "mods/guns/index.html",
        "mods/index.html",
        "mods/maps/index.html",
        "robots.txt",
        "search.json",
        "search/index.html",
        "sitemap.xml",
        "static/site.css",
        "static/site.js",
        "updates.xml",
    ] {
        assert!(names.contains(&want), "{want} missing from {names:?}");
    }
    // The launcher's own parser reads what the builder writes.
    let raw = &a.iter().find(|(n, _)| n == "api/v1/index.json").unwrap().1;
    let parsed = qm_schema::IndexFile::parse(raw).unwrap();
    assert_eq!(parsed.generated_at, NOW);
    assert_eq!(parsed.mods.len(), 2);
    let page = String::from_utf8(
        a.iter()
            .find(|(n, _)| n == "mods/guns/index.html")
            .unwrap()
            .1
            .clone(),
    )
    .unwrap();
    assert!(page.contains("quartermaster://install/guns"));
}

#[test]
fn check_registration_explains_failures() {
    let mut fx = Fx::new("check");
    fx.repo("bob/maps", &[], false);
    fx.mod_dir("bob/maps", "", "maps", None);
    fx.release(
        "bob/maps",
        "v1",
        "2026-11-01T00:00:00Z",
        &[("maps.zip", &["maps"])],
    );
    fx.put("registry/bob-maps.toml", "repository = \"bob/maps\"\n");
    let (md, ok) = check_registration(&fx.src(), &fx.root.join("registry/bob-maps.toml"), SITE);
    assert!(!ok);
    assert!(
        md.contains("Registration check failed")
            && md.contains("[publish]")
            && md.contains("/publish/"),
        "{md}"
    );

    fx.mod_dir("bob/maps", "", "maps", Some("bob/maps"));
    let (md, ok) = check_registration(&fx.src(), &fx.root.join("registry/bob-maps.toml"), SITE);
    assert!(ok, "{md}");
    assert!(
        md.contains("**Mod maps** (`maps`) 1.0.0 from `maps.zip`"),
        "{md}"
    );

    fx.put("registry/bad.toml", "repository = \"not a repo\"\n");
    let (md, ok) = check_registration(&fx.src(), &fx.root.join("registry/bad.toml"), SITE);
    assert!(!ok && md.contains("owner/name"), "{md}");
}

#[test]
fn mod_page_shows_relationships_and_release_notes() {
    let mut fx = Fx::new("relations");
    fx.repo("alice/guns", &["quartermaster-mod"], false);
    fx.mod_dir("alice/guns", "", "guns", Some("alice/guns"));
    let manifest = json!({ "id": "guns", "name": "Guns", "version": "1.0.0",
        "relationships": { "requires": { "gcore": ">=2.0", "base": "*" }, "conflicts": { "old-guns": "*" } } });
    fx.put("repos/alice/guns/files/mod.json", &manifest.to_string());
    let release = json!({ "tag": "v1", "published_at": "2026-11-01T00:00:00Z",
        "notes": "- Fixed <b onclick=\"x()\">reloads</b>\n<script>bad()</script>",
        "assets": [{ "name": "guns.zip", "mods": [{ "id": "guns", "name": "Guns", "version": "1.0.0" }] }] });
    fx.put("repos/alice/guns/release.json", &release.to_string());
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    let p = &b.pages[0];
    assert_eq!(
        p.requires,
        [
            ("base".to_string(), "*".to_string()),
            ("gcore".to_string(), ">=2.0".to_string())
        ]
    );
    let dir = fx.root.join("out");
    site::write_site(
        &site::SiteInput {
            index: &b.index,
            pages: &b.pages,
            wiki: None,
            changelog_html: None,
            contributors_html: None,
            version: None,
            site_url: SITE,
        },
        &dir,
        None,
    )
    .unwrap();
    let html = std::fs::read_to_string(dir.join("mods/guns/index.html")).unwrap();
    assert!(html.contains("<dt>Requires</dt><dd><a href=\"../base/\">base</a>, <a href=\"../gcore/\">gcore</a> &gt;=2.0</dd>"), "{html}");
    assert!(html.contains("<dt>Conflicts with</dt>"));
    assert!(html.contains("Changes in 1.0.0") && html.contains("<b>reloads</b>"));
    assert!(!html.contains("bad()") && !html.contains("onclick"));
}

const WIKI: &str = "# Example Wiki\n\nSee [publishing](#listing-a-mod-in-the-launchers-browse-tab) and the [changelog](../Quartermaster/CHANGELOG.md).\n\n---\n\n# Part 1: Patching (`qm.toml`)\n\n## First patch\n\n```toml\n[[patches]]\nfile = \"main.lua\"\n```\n\n### Keys\n\nText.\n\n---\n\n<!-- group: Sharing -->\n\n# Part 2: Packaging and publishing\n\n## Listing a mod in the launcher's Browse tab\n\nAdd the topic. Back to [keys](#keys).\n";

/// The wiki becomes a page per part, a one-page view, search records and the old `/publish/`
/// address; the changelog becomes a page and gives the wiki its version.
#[test]
fn wiki_and_changelog_are_written() {
    let mut fx = Fx::new("wiki");
    fx.repo("alice/guns", &["quartermaster-mod"], false);
    fx.mod_dir("alice/guns", "", "guns", Some("alice/guns"));
    fx.release(
        "alice/guns",
        "v1",
        "2026-11-01T00:00:00Z",
        &[("guns.zip", &["guns"])],
    );
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    let changelog =
        "# Changelog\n\nVersions are numbered.\n\n## 1.2.0 (in progress)\n\n- wiki: saves\n";
    let wiki = wiki::parse(WIKI, true);
    assert!(wiki.problems.is_empty(), "{:?}", wiki.problems);
    let version = wiki::first_version(changelog);
    let dir = fx.root.join("out");
    site::write_site(
        &site::SiteInput {
            index: &b.index,
            pages: &b.pages,
            wiki: Some(&wiki),
            changelog_html: Some(&wiki::render_page(wiki::changelog_entries(changelog))),
            contributors_html: Some(&wiki::render_page(
                "# Contributors\n\nThanks to Example Name.\n\n<details>\n<summary>Commits</summary>\n\n- one\n\n</details>\n",
            )),
            version: version.as_deref(),
            site_url: SITE,
        },
        &dir,
        None,
    )
    .unwrap();
    let read =
        |rel: &str| std::fs::read_to_string(dir.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));

    let first = read("wiki/index.html");
    assert!(
        first.contains("<a href=\"../wiki/\" aria-current=\"page\">Modding wiki</a>"),
        "{first}"
    );
    assert!(
        first.contains("<a href=\"./\" aria-current=\"page\">Start here</a>"),
        "{first}"
    );
    assert!(
        first.contains("<a href=\"patching/\"><span class=\"num\">1</span>Patching</a>"),
        "{first}"
    );
    assert!(
        first.contains(
            "href=\"packaging-and-publishing/#listing-a-mod-in-the-launchers-browse-tab\""
        ),
        "{first}"
    );
    assert!(first.contains("href=\"../changelog/\""), "{first}");
    // The contributors page: in the top bar, with its own heading and folded list.
    assert!(first.contains("href=\"../contributors/\""), "{first}");
    let thanks = read("contributors/index.html");
    assert!(
        thanks.contains("<a href=\"../contributors/\" aria-current=\"page\">Contributors</a>")
            && thanks.contains("<h1 id=\"contributors\">Contributors</h1>")
            && thanks.contains("<details>\n<summary>Commits</summary>"),
        "{thanks}"
    );
    assert!(
        first.contains("<a class=\"part\" href=\"patching/\">Part 1: Patching</a>"),
        "{first}"
    );
    assert!(first.contains("For QuarterMaster 1.2.0"), "{first}");
    // A group line starts a group of pages: a folded name in the sidebar (open only on its own
    // pages) and a heading in the contents.
    assert!(
        first.contains("<li class=\"grp\"><details><summary class=\"grp-name\">Sharing</summary><ol class=\"parts\"><li><a href=\"packaging-and-publishing/\">")
            && first.contains("<h3 class=\"grp-head\">Sharing</h3><ul class=\"contents\">")
            && !first.contains("group:"),
        "{first}"
    );
    assert!(
        first.contains("<a class=\"next\" rel=\"next\" href=\"patching/\">")
            && !first.contains("rel=\"prev\""),
        "{first}"
    );

    let part = read("wiki/patching/index.html");
    assert!(
        part.contains("<title>Patching - Modding wiki - QuarterMaster</title>"),
        "{part}"
    );
    assert!(
        part.contains("href=\"../../static/site.css\"")
            && part.contains("src=\"../../static/site.js\"")
    );
    // The sidebar lists this page's sections, with the smaller heading nested.
    assert!(part.contains("<ol class=\"secs\"><li><a href=\"#first-patch\">First patch</a><ol><li><a href=\"#keys\">Keys</a></li></ol></li></ol>"), "{part}");
    assert!(
        part.contains("<span class=\"h\">[[patches]]</span>"),
        "{part}"
    );
    assert!(part.contains("<a class=\"prev\" rel=\"prev\" href=\"../\">") && part.contains("href=\"../packaging-and-publishing/\"><small>Next</small>Part 2: Packaging and publishing</a>"), "{part}");
    assert!(
        !part.contains("<details open><summary class=\"grp-name\">"),
        "{part}"
    );
    let last = read("wiki/packaging-and-publishing/index.html");
    assert!(
        last.contains("<details open><summary class=\"grp-name\">Sharing</summary>"),
        "{last}"
    );
    assert!(
        last.contains("href=\"../patching/#keys\"") && !last.contains("rel=\"next\""),
        "{last}"
    );

    // Each heading's page, for an older address whose section moved; the pages say where
    // wiki/ is.
    let anchors: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&read("wiki/anchors.json")).unwrap();
    assert_eq!(
        anchors.get("keys").map(String::as_str),
        Some("patching/"),
        "{anchors:?}"
    );
    assert!(anchors.values().any(|v| v.is_empty()), "{anchors:?}");
    assert!(
        first.contains("<div class=\"docs\" data-wiki=\"./\">"),
        "{first}"
    );
    assert!(
        part.contains("<div class=\"docs\" data-wiki=\"../\">"),
        "{part}"
    );

    // The one-page view holds every part, linked by anchors only.
    let all = read("wiki/all/index.html");
    assert!(
        all.contains("id=\"part-1-patching-qmtoml\"")
            && all.contains("id=\"part-2-packaging-and-publishing\"")
    );
    assert!(
        all.contains(
            "<a href=\"#part-1-patching-qmtoml\"><span class=\"num\">1</span>Patching</a>"
        ),
        "{all}"
    );
    assert!(
        all.contains("<a href=\"#keys\">keys</a>") && all.contains("href=\"../../changelog/\""),
        "{all}"
    );

    assert!(read("publish/index.html").contains(
        "url=../wiki/packaging-and-publishing/#listing-a-mod-in-the-launchers-browse-tab"
    ));
    let log = read("changelog/index.html");
    assert!(
        log.contains("<h2 id=\"120-in-progress\">")
            && log.contains("aria-current=\"page\">Changelog</a>"),
        "{log}"
    );
    // Only the versions: the file's note on how they are numbered is left out.
    assert!(
        log.contains("<h1>Changelog</h1>") && !log.contains("Versions are numbered"),
        "{log}"
    );

    let search: serde_json::Value = serde_json::from_str(&read("search.json")).unwrap();
    let urls: Vec<&str> = search
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["u"].as_str().unwrap())
        .collect();
    assert_eq!(
        urls,
        [
            "wiki/",
            "wiki/patching/",
            "wiki/patching/#first-patch",
            "wiki/patching/#keys",
            "wiki/packaging-and-publishing/",
            "wiki/packaging-and-publishing/#listing-a-mod-in-the-launchers-browse-tab",
            "mods/guns/",
        ]
    );
    let map = read("sitemap.xml");
    for want in [
        "/</loc>",
        "/mods/guns/</loc>",
        "/wiki/</loc>",
        "/wiki/patching/</loc>",
        "/changelog/</loc>",
    ] {
        assert!(
            map.contains(&format!("{SITE}{want}")),
            "{want} missing from {map}"
        );
    }
    assert!(read("robots.txt").contains("Sitemap: https://gamiseus.github.io/sitemap.xml"));
    // The 404 page is served for any address, so its links start at the root.
    assert!(
        read("404.html").contains("href=\"/static/site.css\"")
            && read("404.html").contains("href=\"/mods/\"")
    );
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n not a real picture, but it starts like one";

/// A mod's `[publish] image` becomes its card's picture, copied onto the site. A picture that is
/// missing or is not one leaves the card plain and is reported; the mod is still listed.
#[test]
fn mod_cards_show_the_authors_picture() {
    let mut fx = Fx::new("cards");
    for (full, id, image) in [
        ("alice/guns", "guns", "art/card.png"),
        ("bob/maps", "maps", "missing.png"),
        ("cara/hud", "hud", "notes.png"),
    ] {
        fx.repo(full, &["quartermaster-mod"], false);
        fx.mod_dir(full, "", id, Some(full));
        fx.put(
            &format!("repos/{full}/files/qm.toml"),
            &format!("[manifest]\nversion = \"1.0.0\"\n\n[publish]\nrepository = \"{full}\"\nimage = \"{image}\"\n"),
        );
        fx.release(
            full,
            "v1",
            "2026-11-01T00:00:00Z",
            &[(&format!("{id}.zip"), &[id])],
        );
    }
    let art = fx.root.join("repos/alice/guns/files/art");
    std::fs::create_dir_all(&art).unwrap();
    std::fs::write(art.join("card.png"), PNG).unwrap();
    fx.put("repos/cara/hud/files/notes.png", "just text");

    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    assert_eq!(ids(&b), ["guns", "hud", "maps"]);
    assert!(problems_for(&b, "bob/maps")
        .contains("`missing.png` (the `image`) is not in the repository"));
    assert!(problems_for(&b, "cara/hud").contains("is not a PNG, JPEG, WebP or GIF picture"));

    let dir = fx.root.join("out");
    site::write_site(
        &site::SiteInput {
            index: &b.index,
            pages: &b.pages,
            wiki: None,
            changelog_html: None,
            contributors_html: None,
            version: None,
            site_url: SITE,
        },
        &dir,
        None,
    )
    .unwrap();
    assert_eq!(std::fs::read(dir.join("mods/guns/card.png")).unwrap(), PNG);
    assert!(!dir.join("mods/maps/card.png").exists() && !dir.join("mods/hud/card.png").exists());
    let list = std::fs::read_to_string(dir.join("mods/index.html")).unwrap();
    assert!(
        list.contains("<img class=\"shot\" src=\"guns/card.png\" alt=\"\" loading=\"lazy\">"),
        "{list}"
    );
    assert!(
        list.contains("<div class=\"shot blank\" aria-hidden=\"true\">M</div>"),
        "{list}"
    );
    assert!(
        list.contains("<h2><a href=\"maps/\">Mod maps</a></h2>") && list.contains("id=\"q\""),
        "{list}"
    );
    let page = std::fs::read_to_string(dir.join("mods/guns/index.html")).unwrap();
    assert!(
        page.contains("<img class=\"shot wide\" src=\"card.png\" alt=\"\">"),
        "{page}"
    );
    // The index the launcher reads is unchanged by pictures.
    assert!(!std::fs::read_to_string(dir.join("api/v1/index.json"))
        .unwrap()
        .contains("card.png"));
}

/// With no mods to list, the pages say so instead of showing an empty list and a filter.
#[test]
fn an_empty_mod_list_says_so() {
    let fx = Fx::new("empty");
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    assert!(b.index.mods.is_empty());
    let dir = fx.root.join("out");
    site::write_site(
        &site::SiteInput {
            index: &b.index,
            pages: &b.pages,
            wiki: None,
            changelog_html: None,
            contributors_html: None,
            version: None,
            site_url: SITE,
        },
        &dir,
        None,
    )
    .unwrap();
    let list = std::fs::read_to_string(dir.join("mods/index.html")).unwrap();
    assert!(
        list.contains("<p class=\"empty\">Nothing here yet.</p>") && !list.contains("id=\"q\""),
        "{list}"
    );
    let home = std::fs::read_to_string(dir.join("index.html")).unwrap();
    assert!(
        home.contains("Nothing here yet.") && !home.contains("All mods"),
        "{home}"
    );
    assert!(
        home.contains("href=\"https://github.com/Gamiseus/QuarterMaster/releases\""),
        "{home}"
    );
    // The updates page is gone; each mod's page has its version and changes.
    assert!(
        !dir.join("updates").exists() && !home.contains("updates/"),
        "{home}"
    );
}

/// A release the safety scan holds is not offered, and the site's owner hears of it; a listed
/// version is scanned again when another builder, a changed allowance or a re-uploaded asset
/// could change the answer.
#[test]
fn other_versions_are_scanned_again_when_it_could_matter() {
    let mut fx = Fx::new("versions-rescan");
    fx.repo("alice/guns", &["quartermaster-mod"], false);
    fx.mod_dir("alice/guns", "", "guns", Some("alice/guns"));
    fx.release(
        "alice/guns",
        "v1.0.0",
        "2026-11-01T00:00:00Z",
        &[("guns.zip", &["guns"])],
    );
    let mods = |v: &str| json!([{ "id": "guns", "name": "Mod guns", "version": v }]);
    let rels = json!([
        { "tag": "v1.1.0-beta.1", "published_at": "2026-11-03T00:00:00Z", "prerelease": true,
          "assets": [{ "name": "guns.zip", "mods": mods("1.1.0-beta.1"),
                       "files": { "guns/main.lua": "os.execute('calc')\n" } }] },
        { "tag": "v0.9.0", "published_at": "2026-10-01T00:00:00Z",
          "assets": [{ "name": "guns.zip", "mods": mods("0.9.0") }] }
    ]);
    fx.put("repos/alice/guns/releases.json", &rels.to_string());
    let b = build(&fx.src(), &Registry::new(), &none(), SITE, NOW).unwrap();
    let e = &b.index.mods[0];
    let got: Vec<&str> = e.versions.iter().map(|v| v.version.as_str()).collect();
    assert_eq!(got, ["0.9.0"], "the held beta is not offered");
    let h = b
        .held
        .iter()
        .find(|h| h.held.version == "1.1.0-beta.1")
        .expect("the owner hears of the held beta");
    assert_eq!(h.held.kinds, ["process_execution"]);
    assert_eq!(
        h.kept_version.as_deref(),
        Some("1.0.0"),
        "the latest stays listed"
    );
    assert_eq!(
        e.versions[0].scanned_with,
        qm_site_builder::verify::BUILDER_VERSION
    );

    // Reused as listed only when this builder scanned it, its asset is the same size, and every
    // finding it was allowed is still allowed; otherwise downloaded and scanned again.
    let rebuild = |edit: &dyn Fn(&mut qm_schema::IndexVersion)| {
        let mut previous = b.index.clone();
        previous.mods[0].versions[0].sha256 = "c".repeat(64);
        edit(&mut previous.mods[0].versions[0]);
        let state = qm_site_builder::State {
            owners: None,
            previous: Some(&previous),
        };
        qm_site_builder::build_with(&fx.src(), &Registry::new(), &none(), SITE, NOW, &state)
            .unwrap()
            .index
            .mods[0]
            .versions[0]
            .sha256
            .clone()
    };
    let real = e.versions[0].sha256.clone();
    assert_eq!(rebuild(&|_| {}), "c".repeat(64), "reused as listed");
    assert_eq!(
        rebuild(&|v| v.scanned_with = "0.0.1".into()),
        real,
        "another builder"
    );
    assert_eq!(rebuild(&|v| v.size_bytes += 1), real, "a re-uploaded asset");
    assert_eq!(
        rebuild(&|v| v.allowed_findings = vec!["native_ffi".into()]),
        real,
        "an allowance taken away"
    );
}
