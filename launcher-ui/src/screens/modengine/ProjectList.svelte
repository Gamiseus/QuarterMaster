<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { Badge, Button } from "../../components/ui";
  import type { EngineModKind, EngineProject } from "../../lib/bindings";
  import { engine, type EngineTarget } from "../../lib/stores/engine.svelte";
  import { sessions } from "../../lib/stores/sessions.svelte";

  /** The templates a first mod is most often made from, the plain one first. */
  const STARTERS = ["empty", "replace-images", "replace-sounds", "faction-minimal", "faction-weapons", "weapon-behaviour", "first-patch", "waves", "map-types", "options"];

  interface Props {
    /** Opens a mod after the caller settled unsaved edits. */
    onselect: (target: EngineTarget) => void;
  }

  let { onselect }: Props = $props();

  const KIND: Record<EngineModKind, string> = $derived({
    patch: t("mods.detail_panel.patches"),
    faction: t("mods.overview_tab.faction"),
    assets: t("modengine.project_list.assets"),
    unmanaged: t("modengine.project_list.unmanaged"),
  });

  let filter = $state("");
  /** A mod of the workspace has its copy or link in the library too: it is listed once. */
  const installed = $derived(engine.library.filter((m) => !engine.projects?.projects.some((p) => p.id === m.id)));
  const library = $derived(installed.filter((m) => m.name.toLowerCase().includes(filter.trim().toLowerCase())));
  let mine = $state("");
  const all = $derived(engine.projects?.projects ?? []);
  /** Those opened last come first, then the others by name. */
  const projects = $derived(
    all
      .filter((p) => `${p.name} ${p.folder}`.toLowerCase().includes(mine.trim().toLowerCase()))
      .sort((a, b) => (sessions.opened[b.folder] ?? 0) - (sessions.opened[a.folder] ?? 0)),
  );
  const starters = $derived(STARTERS.flatMap((id) => engine.templates.find((x) => x.id === id) ?? []));

  $effect(() => {
    engine.loadTemplates().catch(() => {});
  });

  /** When a mod was last open: the time today, else the day. */
  function opened(folder: string): string {
    const at = sessions.opened[folder];
    if (!at) return "";
    const d = new Date(at);
    return d.toDateString() === new Date().toDateString() ? d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : d.toLocaleDateString([], { day: "numeric", month: "short" });
  }

  function checkBadge(p: EngineProject): { tone: "ok" | "warn" | "danger"; text: string } | null {
    const c = p.last_check;
    if (!c) return null;
    if (c.errors > 0) return { tone: "danger", text: t("modengine.common.errors", { count: c.errors }) };
    if (c.warnings > 0) return { tone: "warn", text: t("modengine.common.warnings", { count: c.warnings }) };
    return { tone: "ok", text: t("modengine.project_list.checked") };
  }
</script>

<div class={["lists", { few: all.length <= 8 }]}>
  <section aria-label={t("modengine.project_list.mods_in_the_workspace")}>
    <header class="qm-band">
      <h2>{t("modengine.project_list.workspace")}</h2>
      {#if all.length > 8}<input type="search" placeholder={t("modengine.outline.filter")} aria-label={t("modengine.outline.filter")} bind:value={mine} />{/if}
    </header>
    {#if all.length === 0}
      <p class="empty">{t("modengine.project_list.no_mod_folders_in_the")}</p>
    {:else}
      <ul class="mods">
        {#each projects as p, i (p.folder)}
          {@const badge = checkBadge(p)}
          <li>
            <!-- svelte-ignore a11y_autofocus -->
            <button type="button" class="item" autofocus={i === 0 && sessions.opened[p.folder] !== undefined} onclick={() => onselect({ kind: "workspace", folder: p.folder })}>
              <span class="name">{p.name}{#if projects.some((o) => o !== p && o.name === p.name)}<span class="meta">{p.folder}</span>{/if}</span>
              <span class="meta">{KIND[p.kind]}</span>
              <span class="meta">{p.version ?? ""}</span>
              {#if badge}<Badge tone={badge.tone}>{badge.text}</Badge>{:else}<span></span>{/if}
              <span class="meta when" title={opened(p.folder) ? t("modengine.project_list.last_open") : undefined}>{opened(p.folder)}</span>
            </button>
          </li>
        {:else}
          <li class="empty">{t("modengine.outline.nothing_found")}</li>
        {/each}
      </ul>
    {/if}
  </section>
  <section class="new" aria-label={t("modengine.project_list.new_mod")}>
    <header class="qm-band">
      <h2>{t("modengine.project_list.new_mod")}</h2>
      <Button size="sm" onclick={() => engine.openTemplates("new")}>{t("modengine.project_list.all_templates")}</Button>
    </header>
    <ul>
      {#each starters as x (x.id)}
        <li>
          <button type="button" class="item starter" onclick={() => engine.openTemplates("new", x.id)}>
            <span class="name">{x.name}</span>
            <span class="meta">{qm(x.summary)}</span>
          </button>
        </li>
      {/each}
    </ul>
  </section>
  <section aria-label={t("modengine.project_list.installed_library_mods")}>
    <header class="qm-band">
      <h2>{t("modengine.project_list.library")} <span class="meta">{t("modengine.project_list.read_only", { count: installed.length })}</span></h2>
      {#if installed.length > 8}<input type="search" placeholder={t("modengine.outline.filter")} aria-label={t("modengine.outline.filter")} bind:value={filter} />{/if}
    </header>
    <ul>
      {#each library as m (`${m.id}@${m.version}`)}
        <li class="lib">
          <button type="button" class="item" onclick={() => onselect({ kind: "library", id: m.id, version: m.version, name: m.name })}>
            <span class="name">{m.name}</span>
            <span class="meta">{m.version}</span>
          </button>
          <Button size="sm" variant="ghost" disabled={engine.copying} aria-label={t("modengine.project_list.copy_label", { name: m.name })} onclick={() => engine.copyToWorkspace(m).catch(() => {})}>
            {t("modengine.common.copy_to_workspace")}
          </Button>
        </li>
      {:else}
        <li class="empty">{installed.length === 0 ? t("modengine.project_list.no_mods_are_installed") : t("modengine.outline.nothing_found")}</li>
      {/each}
    </ul>
  </section>
</div>

<style>
  .lists {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, calc(var(--qm-text-13) * 30)), 1fr));
    align-items: start;
    gap: var(--qm-space-4);
  }

  /* With a few mods the installed ones stand below them, beside the templates. */
  @container (min-width: 50em) {
    .lists.few {
      grid-template-columns: 1fr 1fr;
      grid-template-rows: auto 1fr;
    }

    .few > .new {
      grid-area: 1 / 2 / 3 / 3;
    }
  }

  section {
    min-width: 0;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-md);
    background: var(--qm-canvas);
  }

  input {
    height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
    font-size: var(--qm-text-13);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li + li {
    border-top: 1px solid var(--qm-border);
  }

  /* One set of columns for the whole list, so kinds and versions stand below one another. */
  .mods {
    display: grid;
    grid-template-columns: minmax(8em, 1fr) auto auto auto auto;
  }

  .mods > li {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
  }

  .mods .item {
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
  }

  .item {
    display: grid;
    flex: 1;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-3);
    width: 100%;
    min-width: 0;
    min-height: calc(var(--qm-row-h) + 4px);
    padding: var(--qm-space-1) var(--qm-space-3);
    border: 0;
    background: none;
    text-align: left;
  }

  .item:hover {
    background: var(--qm-hover);
  }

  .item:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  .name {
    overflow-wrap: anywhere;
  }

  .name .meta {
    margin-left: var(--qm-space-2);
  }

  .meta {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    font-weight: 400;
  }

  .lib {
    display: flex;
    align-items: center;
    padding-right: var(--qm-space-2);
  }

  .lib .item {
    grid-template-columns: minmax(8em, 1fr) auto;
  }

  .item.starter {
    grid-template-columns: minmax(0, 1fr);
    gap: 0;
  }

  .when {
    text-align: right;
  }

  .empty {
    margin: 0;
    padding: var(--qm-space-3);
    color: var(--qm-text-muted);
  }
</style>
