import type { CatalogQuery, CatalogResult, UpdatesReport } from "../../bindings";
import { emitMock } from "../../events";
import { catalogFixture } from "../catalog";
import { mods, ready, settings, updatesReport } from "../fixtures";
import { runMockJob } from "../jobs";
import { ensureNotRunning, fail, log, state, type Handlers } from "../state";

const invalidate = (scope: "updates" | "mods" | "catalog") => emitMock({ type: "invalidated", scope });

/** QuarterMaster's own update, once installed in this mock session. */
let launcherUpdated = false;

function report(): UpdatesReport {
  const offered = Boolean(state.init.launcherUpdate) && !launcherUpdated;
  return {
    ...updatesReport,
    launcher: {
      ...updatesReport.launcher,
      ...(offered ? { latest_version: "9.9.0", release_tag: "v9.9.0", update_available: true } : {}),
      ...(launcherUpdated ? { current_version: "9.9.0", latest_version: "9.9.0", release_tag: "v9.9.0" } : {}),
      rollback_available: launcherUpdated,
    },
  };
}

function installUpdate(modId: string) {
  ensureNotRunning();
  const info = updatesReport.mods.find((m) => m.mod_id === modId && m.update_available);
  if (!info) fail("not_found", `No update for '${modId}'.`);
  log.updateInstalls.push(modId);
  return runMockJob("mod_update_install", `Updating ${info.name}`, () => {
    ensureNotRunning();
    const m = mods.find((x) => x.id === modId);
    if (m) {
      // The setting decides whether the version it updates from stays installed.
      const kept = settings.keep_old_mod_versions ? m.installed_versions : [];
      m.version = info.latest_version;
      m.installed_versions = [...new Set([info.latest_version, ...kept])];
    }
    info.installed_version = info.latest_version;
    info.update_available = false;
    invalidate("mods");
    invalidate("updates");
    return { output: modId };
  });
}

const filter = (v: string | null | undefined) => (v && v.trim() && v.trim().toLowerCase() !== "all" ? v.trim().toLowerCase() : null);

/** `a` is a later dotted version than `b` (numbers only, as the fixtures are). */
function newer(a: string, b: string): boolean {
  const pa = a.split(".").map(Number);
  const pb = b.split(".").map(Number);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    if ((pa[i] ?? 0) !== (pb[i] ?? 0)) return (pa[i] ?? 0) > (pb[i] ?? 0);
  }
  return false;
}

function catalogGet(query: CatalogQuery) {
  const text = filter(query.text);
  const topic = filter(query.topic);
  const source = filter(query.source);
  const entries = catalogFixture
    .map(({ entry }) => {
      const installed = mods.find((m) => m.name.toLowerCase() === entry.name.toLowerCase());
      const installed_version = installed?.version ?? null;
      const installed_newer = installed_version !== null && entry.latest_version !== null && newer(installed_version, entry.latest_version);
      return { ...entry, installed: installed !== undefined, installed_version, installed_newer };
    })
    .filter(
      (e) =>
        (!text || [e.name, e.description, e.owner, e.repo_full_name].some((s) => s.toLowerCase().includes(text))) &&
        (!topic || e.topics.includes(topic)) &&
        (!source || e.source_type.toLowerCase() === source),
    );
  const result: CatalogResult = {
    catalog: entries,
    total_count: entries.length,
    is_cached: true,
    query: text ?? "",
    rate_limited: false,
    error_message: null,
    offline: false,
    copy_from: "2026-11-05T18:30:00Z",
  };
  return ready(result);
}

function catalogInstall(downloadUrl: string, alongside = false) {
  ensureNotRunning();
  const item = catalogFixture.find((c) => c.entry.download_url === downloadUrl || c.entry.versions.some((v) => v.download_url === downloadUrl));
  if (!item) fail("invalid_input", "This download is not in the catalog.");
  log.catalogInstalls.push(downloadUrl);
  // One of the entry's other versions (an older release or a beta) installs that version.
  const picked = item.entry.versions.find((v) => v.download_url === downloadUrl);
  return runMockJob("catalog_install", `Installing ${item.entry.name}`, () => {
    ensureNotRunning();
    const id = item.manifest.id;
    const version = picked ? picked.version : item.manifest.version;
    const existing = mods.find((m) => m.id === id);
    if (existing) {
      // A picked version goes beside the one there is, for the active profile.
      if (!alongside) existing.version = version;
      existing.installed_versions = [...new Set([...existing.installed_versions, version])];
    } else {
      mods.push({
        id,
        name: item.entry.name,
        version,
        authors: [item.entry.owner],
        category: null,
        enabled: false,
        patch_count: 0,
        installed_versions: [version],
        is_workspace_linked: false,
        has_config: false,
        load_priority: Math.max(0, ...mods.map((m) => m.load_priority)) + 10,
        kind: "managed",
        faction: null,
      });
    }
    invalidate("mods");
    invalidate("catalog");
    return { output: id };
  });
}

export const handlers: Handlers = {
  updates_get: () => ready(report()),
  updates_refresh: () => {
    log.updateChecks++;
    return runMockJob("updates_refresh", "Checking for updates", () => {
      invalidate("updates");
      return {};
    });
  },
  mod_update_install: (args) => installUpdate(String(args.modId)),
  launcher_update_install: () => {
    ensureNotRunning();
    if (!report().launcher.update_available) fail("invalid_input", "No QuarterMaster update is available.");
    log.launcherUpdates.push("install");
    return runMockJob("launcher_update_download", "Downloading", () => ({ output: "9.9.0" }));
  },
  // The real launcher closes and starts again here; the mock carries on as the new version.
  launcher_update_apply: () => {
    ensureNotRunning();
    log.launcherUpdates.push("apply");
    launcherUpdated = true;
    setTimeout(() => invalidate("updates"), 0);
    return null;
  },
  launcher_update_rollback: () => {
    ensureNotRunning();
    log.launcherUpdates.push("rollback");
    launcherUpdated = false;
    setTimeout(() => invalidate("updates"), 0);
    return null;
  },
  catalog_get: (args) => catalogGet(args.query as CatalogQuery),
  catalog_refresh: () =>
    runMockJob("catalog_refresh", "Loading community catalog", () => {
      invalidate("catalog");
      return {};
    }),
  catalog_install: (args) => catalogInstall(String(args.downloadUrl)),
  catalog_install_version: (args) => catalogInstall(String(args.downloadUrl), true),
};
