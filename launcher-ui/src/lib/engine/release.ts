/** Pure helpers for the Release view: GitHub's new-release page and the site listing text. */
import { t } from "../i18n.svelte";
import type { ReleaseChange } from "../bindings";
import { nameOf } from "./keys";
import { words } from "./things";

/** Values named in one line before the rest is only counted. */
const VALUES = 4;

/** A line for each thing that changed, and one for all pictures and sounds, as a start for the changelog. */
export function changeLines(changes: ReleaseChange[]): string[] {
  const art = (c: ReleaseChange) => c.kind === "sprite" || c.kind === "sound" || c.kind === "font";
  const name = (c: ReleaseChange) => c.name || (c.id ? words(c.id) : c.kind);
  const all = changes.filter((c) => !art(c));
  const of = (how: ReleaseChange["how"]) => all.filter((c) => c.how === how);
  const out = [
    ...of("new").map((c) => t("modengine.release_view.line_new", { name: name(c) })),
    ...of("changed").map((c) => {
      const said = c.values.slice(0, VALUES).map((v) => {
        const key = nameOf(v.key.split(".").at(-1) ?? v.key, false).toLowerCase();
        return v.was && v.now && v.was.length + v.now.length < 60 ? t("modengine.release_view.from_to", { key, was: v.was, now: v.now }) : key;
      });
      const rest = c.values.length - said.length;
      return t("modengine.release_view.line_changed", { name: name(c), values: [...said, ...(rest > 0 ? [t("modengine.release_view.and_more", { count: rest })] : [])].join(", ") });
    }),
    ...of("gone").map((c) => t("modengine.release_view.line_gone", { name: name(c) })),
  ];
  const drawn = changes.filter((c) => art(c) && c.how !== "gone").length;
  if (drawn > 0) out.push(t("modengine.release_view.line_art", { count: drawn }));
  return [...new Set(out)];
}

/** GitHub's new-release page for `owner/repo`, with the tag, title and notes filled in. */
export function releasePageUrl(repository: string, version: string, name: string, lines: string[]): string {
  const params = new URLSearchParams({
    tag: `v${version}`,
    title: `${name} ${version}`,
    body: lines.map((l) => `- ${l}`).join("\n"),
  });
  return `https://github.com/${repository}/releases/new?${params.toString()}`;
}

/** The site registry file's line for the repository, and the file's name. */
export function registryText(repository: string): { file: string; text: string } {
  const owner = repository.split("/")[0] || "your-name";
  return { file: `registry/${owner}.toml`, text: `repository = ${JSON.stringify(repository || "your-name/your-repo")}\n` };
}

/** Changelog lines from a text box: one per line, list marks removed, blanks dropped. */
export function changelogLines(text: string): string[] {
  return text
    .split("\n")
    .map((l) => l.trim().replace(/^[-*]\s*/, "").trim())
    .filter((l) => l !== "");
}
