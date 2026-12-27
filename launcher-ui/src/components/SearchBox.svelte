<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { stateBadge } from "../lib/patches/state";
  import { app, type Page } from "../lib/stores/app.svelte";
  import { loadOrder } from "../lib/stores/loadorder.svelte";
  import { mods } from "../lib/stores/mods.svelte";
  import { patches } from "../lib/stores/patches.svelte";
  import { patchView } from "../lib/stores/patchview.svelte";
  import { profiles } from "../lib/stores/profiles.svelte";
  import { saves } from "../lib/stores/saves.svelte";
  import { sidebar } from "../lib/stores/sidebar.svelte";
  import { settingsView, SETTINGS_PARTS } from "../screens/settings/parts.svelte";
  import { openMod, openPatch, openPatches } from "../screens/mods/mods-view.svelte";
  import FindBox, { type Hit } from "./FindBox.svelte";

  const installed = $derived(mods.list.status === "ready" ? mods.list.data : []);

  function showSetting(part: string, row?: string) {
    settingsView.show = { part, row };
    app.goTo("settings");
  }

  function hits(): Hit[] {
    const out: Hit[] = installed.map((m) => ({ key: `mod:${m.id}`, label: m.name, kind: t("components.search_box.mod"), go: () => openMod(m.id, "overview") }));
    for (const p of profiles.list) {
      out.push({ key: `profile:${p.id}`, label: p.name, kind: t("components.search_box.profile"), go: () => (sidebar.pickedProfile = p.id) });
    }
    for (const s of saves.list ?? []) {
      out.push({
        key: `save:${s.profile.id}`,
        label: s.profile.name,
        kind: t("components.pre_launch_dialog.save_slot"),
        go: () => {
          saves.selected = s.profile.id;
          app.goTo("saves");
        },
      });
    }
    const pages: [Page, string][] = [
      ["mods", t("mods.mods_screen.mods")],
      ["browse", t("common.browse")],
      ["patches", t("mods.detail_panel.patches")],
      ["saves", t("saves.saves_screen.saves")],
      ["diagnostics", t("diagnostics.diagnostics_screen.diagnostics")],
      ["settings", t("common.settings")],
    ];
    for (const [page, label] of pages) out.push({ key: `page:${page}`, label, kind: t("components.search_box.page"), go: () => app.goTo(page) });
    for (const p of SETTINGS_PARTS) {
      out.push({
        key: `settings:${p.id}`,
        label: p.label(),
        kind: t("common.settings"),
        go: () => showSetting(p.id),
      });
      for (const r of p.rows()) {
        out.push({ key: `setting:${p.id}:${r.label}`, label: r.label, also: r.also, kind: `${t("common.settings")}, ${p.label()}`, go: () => showSetting(p.id, r.label) });
      }
    }
    for (const m of installed) {
      const e = patches.get(m.id);
      if (e.status !== "ready") continue;
      // A patch of several files is in the list once for each.
      for (const p of new Map(e.data.map((x) => [x.patch_id, x])).values()) {
        // One that did not go in is found by that, too: "broken".
        const state = p.state === "applied" ? undefined : stateBadge(p.state).label;
        const kind = t("components.search_box.patch_of", { mod: m.name });
        out.push({ key: `patch:${p.patch_id}`, label: p.name ?? p.patch_id, also: state, kind: state ? `${state}, ${kind}` : kind, go: () => openPatch(p.patch_id) });
      }
    }
    const sim = loadOrder.simulation;
    if (sim.status === "ready") {
      for (const f of sim.data.file_stats) {
        const also = f.conflicts > 0 ? t("components.health_summary.conflicts", { count: f.conflicts }) : undefined;
        out.push({
          key: `file:${f.target_file}`,
          label: f.target_file,
          also,
          kind: also ? `${also}, ${t("components.search_box.file")}` : t("components.search_box.file"),
          go: () => {
            patchView.view = "changes";
            patchView.selectFile(f.target_file);
            openPatches();
          },
        });
      }
    }
    return out;
  }
</script>

<FindBox
  {hits}
  placeholder={t("components.search_box.find")}
  shortcut="k"
  onopen={() => patches.loadAll(installed.filter((m) => m.patch_count > 0).map((m) => m.id))}
/>
