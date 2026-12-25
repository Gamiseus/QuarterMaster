//! The publishing rule and the site, against recorded fixtures.
use qm_schema::Listing;
use qm_site_builder::source::{FixtureSource, Registry, RegistryEntry};
use qm_site_builder::{build, site, wiki};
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
