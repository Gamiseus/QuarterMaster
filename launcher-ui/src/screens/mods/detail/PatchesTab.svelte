<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Badge, Button, Callout, Section, Skeleton, Switch, TextField } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { commands, type CompatChangesView, type DetectedConflict, type ModPatchStatus } from "../../../lib/bindings";
  import { changedBy, changedMods, idleLines, ignoredLines } from "../../../lib/patches/compat";
  import { stateBadge } from "../../../lib/patches/state";
  import { patchSwitch, patchUndoKey } from "../../../lib/stores/patchswitch.svelte";
  import { explainConflict, isNote, isRecordless } from "../../../lib/patches/explain";
  import { foldConflicts } from "../../../lib/patches/groups";
  import FailureGroupRow from "../patches/FailureGroupRow.svelte";
  import { fixes } from "../../../lib/stores/fixes.svelte";
  import { loadOrder } from "../../../lib/stores/loadorder.svelte";
  import { mods } from "../../../lib/stores/mods.svelte";
  import { patches } from "../../../lib/stores/patches.svelte";
  import { openPatch } from "../mods-view.svelte";
  import { showEngine } from "../../../lib/engine/windows";
  import { resolver } from "../../../lib/stores/resolver.svelte";

  interface Props {
    modId: string;
    /** Why the patches cannot be switched now; null when they can. */
    blocked: string | null;
    /** A workspace mod: each patch can open in QM Engine's Patch Studio. */
    workspaceMod?: { id: string; name: string; version: string } | null;
  }

  let { modId, blocked, workspaceMod = null }: Props = $props();

  const canMutate = $derived(blocked === null);

  const entry = $derived(patches.get(modId));
  const list = $derived(entry.status === "ready" ? entry.data : []);
  const named = $derived.by(() => {
    const byId = new Map<string, DetectedConflict>();
    for (const p of list) for (const c of p.conflicts) byId.set(c.id, c);
    return [...byId.values()];
  });
  /** Info notes (`multi_match`) are not conflicts: shown as notes, with nothing to resolve. */
  const conflicts = $derived(named.filter((c) => !isNote(c)));
  /** Failures caused by another patch fold under it (G10). */
  const rows = $derived(
    foldConflicts(conflicts, loadOrder.simulation.status === "ready" ? (loadOrder.simulation.data.failure_groups ?? []) : []),
  );
  const notes = $derived(named.filter(isNote));
  /** This mod's conflicts that no patch row has (a module, a `[vars]` name). */
  const modConflicts = $derived(
    loadOrder.simulation.status === "ready"
      ? loadOrder.simulation.data.conflicts.filter(
          (c) => isRecordless(c) && (c.mod_a_id === modId || c.mod_b_id === modId) && !named.some((n) => n.id === c.id),
        )
      : [],
  );

  /** What this mod's compatibility overrides did, and its rungs that are never used (§11.6). */
  let compat = $state<CompatChangesView | null>(null);
  let compatSeq = 0;
  async function loadCompat(id: string) {
    const mine = ++compatSeq;
    try {
      const r = await call(commands.compatChangesGet(id), { expect: ["not_found"] });
      if (mine === compatSeq) compat = r.status === "ready" ? r.data : null;
    } catch {
      if (mine === compatSeq) compat = null;
    }
  }

  // Refetched with the patch rows: both follow the load order and the mod set.
  $effect(() => {
    void entry;
    void loadCompat(modId);
  });

  const modNames = $derived({ qm_glue: t("common.your_adjustments"), ...Object.fromEntries((mods.list.status === "ready" ? mods.list.data : []).map((m) => [m.id, m.name])) } as Record<string, string>);
  const modName = (id: string) => modNames[id] ?? id;
  const simOverrides = $derived(loadOrder.simulation.status === "ready" ? (loadOrder.simulation.data.overrides ?? []) : []);
  const changes = $derived(compat ? changedMods(compat) : []);
  const ignored = $derived(compat ? ignoredLines(compat) : []);
  const idle = $derived(compat ? idleLines(compat) : []);

  /** The search appears from this many patches. */
  const FIND_FROM = 12;
  let text = $state("");
  const query = $derived(list.length > FIND_FROM ? text.trim().toLowerCase() : "");
  const found = $derived(query ? list.filter((p) => nameOf(p).toLowerCase().includes(query) || p.target_file.toLowerCase().includes(query)) : list);

  /** The patches under the groups their author gave them, in the order the groups first appear;
   * patches with no group come last. One section with no heading when no patch has a group. */
  const sections = $derived.by(() => {
    const out: { group: string | null; items: ModPatchStatus[] }[] = [];
    for (const p of found) {
      const group = p.group ?? null;
      let s = out.find((x) => x.group === group);
      if (!s) out.push((s = { group, items: [] }));
      s.items.push(p);
    }
    return [...out.filter((s) => s.group !== null), ...out.filter((s) => s.group === null)];
  });
  const grouped = $derived(sections.some((s) => s.group !== null));

  const nameOf = (p: ModPatchStatus) => p.name ?? p.patch_id;
  /** This mod's patches by id, so a conflict names them as the list above does. */
  const patchName = (id: string) => {
    const p = list.find((x) => x.patch_id === id);
    return p ? nameOf(p) : id;
  };

  const isOn = (p: ModPatchStatus) => patchSwitch.isOn(p.patch_id, p.state !== "disabled");
  const ids = (l: ModPatchStatus[]) => [...new Set(l.map((p) => p.patch_id))];
  const offIds = $derived(ids(list.filter((p) => !isOn(p))));
  const onIds = $derived(ids(list.filter(isOn)));

  /** Undo works on the patches while the focus is among them. */
  function onkeydown(e: KeyboardEvent) {
    // In the search, the keys undo the typing.
    if ((e.target as HTMLElement).closest('input:not([type="checkbox"])')) return;
    if (patchUndoKey(e)) e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="patches" {onkeydown}>
  {#if ignored.length > 0}
    <Callout tone="warn" title={t("mods.patches_tab.quartermaster_ignores_some_of_this")}>
      <ul class="lines" aria-label={t("mods.patches_tab.ignored_changes")}>
        {#each ignored as line, i (`${line}:${i}`)}<li>{line}</li>{/each}
      </ul>
    </Callout>
  {/if}
  {#if entry.status === "loading"}
    <div aria-busy="true" aria-label={t("mods.patches_tab.loading_patches")}><Skeleton lines={3} /></div>
  {:else if entry.status === "error"}
    <div class="error" role="alert">
      <p>{qm(entry.message)}</p>
      <Button size="sm" onclick={() => patches.load(modId).catch(() => {})}>{t("common.retry")}</Button>
    </div>
  {:else if list.length === 0}
    <p class="qm-muted">{t("mods.patches_tab.this_mod_has_no_patches")}</p>
  {:else}
    <p class="qm-muted">{blocked ?? t("mods.patches_tab.the_changes_this_mod_makes")}</p>
    <div class="box">
    <div class="qm-band all">
      {#if ids(list).length > 1}
        <Switch
          checked={offIds.length === 0}
          indeterminate={offIds.length > 0 && onIds.length > 0}
          label={t("mods.patches_tab.all_of_this_mod")}
          disabled={!canMutate}
          onCheckedChange={(v: boolean) => patchSwitch.set(v ? offIds : onIds, modName(modId), v)}
        />
        {#if offIds.length > 0}<span class="qm-muted">{t("mods.patches_tab.disabled_count", { count: offIds.length })}</span>{/if}
      {/if}
      {#if patchSwitch.undoName !== null || patchSwitch.redoName !== null}
        <span class="undo">
          {#if patchSwitch.undoName !== null}
            <Button size="sm" variant="ghost" title="{patchSwitch.undoName} (Ctrl+Z)" disabled={!canMutate} onclick={() => void patchSwitch.undo()}>{t("common.undo")}</Button>
          {/if}
          {#if patchSwitch.redoName !== null}
            <Button size="sm" variant="ghost" title="{patchSwitch.redoName} (Ctrl+Y)" disabled={!canMutate} onclick={() => void patchSwitch.redo()}>{t("common.redo")}</Button>
          {/if}
        </span>
      {/if}
    </div>
    {#if list.length > FIND_FROM}
      <div class="find">
        <TextField label={t("mods.patches_tab.find")} hideLabel placeholder={t("mods.patches_tab.find")} bind:value={text} />
        {#if found.length === 0}<p class="qm-muted">{t("mods.patches_tab.none_found")}</p>{/if}
      </div>
    {/if}
    <ul class="rows">
      <!-- A patch with several target files has a row per file: the file is part of the key. -->
      {#each sections as sec (sec.group ?? "")}
      {#if grouped}
        {@const title = sec.group ?? t("mods.patches_tab.other_patches")}
        {@const off = ids(sec.items.filter((p) => !isOn(p)))}
        {@const on = ids(sec.items.filter(isOn))}
        <li class="group-label" data-testid="patch-group">
          <Switch checked={off.length === 0} indeterminate={off.length > 0 && on.length > 0} label={title} disabled={!canMutate} onCheckedChange={(v: boolean) => patchSwitch.set(v ? off : on, title, v)} />
        </li>
      {/if}
      {#each sec.items as p (`${p.patch_id}|${p.target_file}`)}
        {@const on = isOn(p)}
        {@const badge = stateBadge(on ? p.state : "disabled")}
        <li class={["row", { off: !on }]}>
          <Switch checked={on} label={t("mods.mod_row.enable", { name: nameOf(p) })} hideLabel disabled={!canMutate} onCheckedChange={(v: boolean) => patchSwitch.set([p.patch_id], nameOf(p), v)} />
          <div class="main">
            <span class="name">{nameOf(p)}</span>
            <span class="sub">
              <code class="file">{p.target_file}</code>
              {#if !on || p.state !== "applied"}<Badge tone={badge.tone}>{badge.label}</Badge>{/if}
              {#if fixes.forPatch(p.patch_id, modId).length > 0}<Badge tone="accent">{t("mods.patches_tab.fixed_by_you")}</Badge>{/if}
              {#each changedBy(simOverrides, modId, p.patch_id, p) as m (m)}<Badge tone="info">{t("mods.patches_tab.changed_by", { name: modName(m) })}</Badge>{/each}
            </span>
          </div>
          {#if p.target_file}
            <Button size="sm" variant="ghost" aria-label={t("mods.patches_tab.show_label", { name: nameOf(p) })} onclick={() => openPatch(p.patch_id)}>{t("common.show")}</Button>
          {/if}
          {#if workspaceMod}
            <Button
              size="sm"
              variant="ghost"
              aria-label={t("mods.patches_tab.edit_label", { name: nameOf(p) })}
              onclick={() => workspaceMod && showEngine(workspaceMod, true, p.patch_id).catch(() => {})}
            >
              {t("common.edit")}
            </Button>
          {/if}
        </li>
      {/each}
      {/each}
    </ul>
    </div>
  {/if}

  {#if changes.length > 0 || idle.length > 0}
    <Section title={changes.length > 0 ? t("mods.patches_tab.changes_of", { mods: changes.map(modName).join(", ") }) : t("mods.patches_tab.changes_other")} aria-label={t("mods.patches_tab.changes_to_other_mods")}>
      {#if compat && compat.applied.length > 0}
        <ul class="lines" aria-label={t("mods.patches_tab.changes_it_makes")}>
          {#each compat.applied as o, i (`${o.target}:${i}`)}<li>{qm(o.detail)}.</li>{/each}
        </ul>
      {/if}
      {#if idle.length > 0}
        <ul class="lines qm-muted" aria-label={t("mods.patches_tab.changes_not_in_use_now")}>
          {#each idle as line, i (`${line}:${i}`)}<li>{line}</li>{/each}
        </ul>
      {/if}
    </Section>
  {/if}

  {#if conflicts.length > 0 || modConflicts.length > 0}
    <Section title={t("mods.patches_tab.conflicts")} flush>
      <div class="conflicts">
      {#each rows as r (r.kind === "one" ? r.conflict.id : `group:${r.group.target_file}:${r.group.root}`)}
        {#if r.kind === "one"}
          {@const c = r.conflict}
          <div class="conflict">
            <!-- In plain words with the mods' names, as the resolver says it. -->
            <p>{explainConflict(c, { records: [], modName, patchName })}</p>
            <code class="file">{c.target_file}</code>
            <!-- Every fix goes through the resolver, which previews its impact before Apply. -->
            <div class="actions">
              <Button size="sm" variant="primary" onclick={() => resolver.show(c.id)}>{t("common.resolve")}</Button>
            </div>
          </div>
        {:else}
          <div class="conflict">
            <FailureGroupRow row={r} {modName} onresolve={(id) => resolver.show(id)} />
            <code class="file">{r.group.target_file}</code>
          </div>
        {/if}
      {/each}
      {#each modConflicts as c (c.id)}
        <div class="conflict" data-testid="mod-conflict">
          <p>{explainConflict(c, { records: [], modName })}</p>
          {#if c.target_file}<code class="file">{c.target_file}</code>{/if}
        </div>
      {/each}
      </div>
    </Section>
  {/if}

  {#if notes.length > 0}
    <Section title={t("mods.patches_tab.notes")} flush>
      <div class="conflicts">
      {#each notes as c (c.id)}
        <div class="conflict">
          <p>{qm(c.description)}</p>
          <code class="file">{c.target_file}</code>
        </div>
      {/each}
      </div>
    </Section>
  {/if}
</div>

<style>
  .patches {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .box {
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-md);
  }

  .all:not(:has(*)) {
    display: none;
  }

  .find {
    padding: var(--qm-space-2) var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
  }

  p {
    margin: 0;
  }

  .error {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--qm-space-2);
  }

  /* As many columns of patches as fit: a mod with dozens of patches fills a wide panel
     instead of one long list down its left edge. */
  .rows {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, calc(var(--qm-text-13) * 32)), 1fr));
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* An author's group: a small label above its patches. */
  .group-label {
    /* Its own line, across the columns the rows flow into. */
    grid-column: 1 / -1;
    padding: var(--qm-space-1) var(--qm-space-3);
    background: var(--qm-band);
    box-shadow: 0 1px var(--qm-border);
    font-weight: 600;
  }

  .all {
    justify-content: flex-start;
  }

  .undo {
    display: flex;
    margin-left: auto;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    padding: var(--qm-space-1) var(--qm-space-3);
    /* Under each row, and past the box's own edge in the last line. */
    box-shadow: 0 1px var(--qm-border);
    font-size: var(--qm-text-13);
  }

  .row > :global(:first-child) {
    margin-right: var(--qm-space-1);
  }

  .off .name {
    color: var(--qm-text-muted);
  }

  .sub {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--qm-space-3);
  }

  .main {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    overflow-wrap: anywhere;
  }

  .file {
    color: var(--qm-text-muted);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }

  .lines {
    margin: 0;
    padding-left: var(--qm-space-4);
  }

  .conflicts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, calc(var(--qm-text-13) * 32)), 1fr));
  }

  .conflict {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    padding: var(--qm-space-2) var(--qm-space-3);
    box-shadow: 0 1px var(--qm-border);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-2);
    margin-top: var(--qm-space-1);
  }
</style>
