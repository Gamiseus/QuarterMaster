<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Badge, Button, Inset, KeyValueList, Section } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { commands, type DetectedConflict, type PatchDetail, type PatchExecutionRecord } from "../../../lib/bindings";
  import { dependentsToDisable, requirementsToEnable } from "../../../lib/patches/cascade";
  import { explainConflict, isNote, recordNotes, runsAsValue } from "../../../lib/patches/explain";
  import { changedBy, modOfName, namesPatch, tiedTo } from "../../../lib/patches/compat";
  import { badgeOf } from "../../../lib/patches/fixlist";
  import { fixes } from "../../../lib/stores/fixes.svelte";
  import { loadOrder } from "../../../lib/stores/loadorder.svelte";
  import { patches } from "../../../lib/stores/patches.svelte";
  import { patchView } from "../../../lib/stores/patchview.svelte";
  import { resolver } from "../../../lib/stores/resolver.svelte";
  import CascadeDialog from "./CascadeDialog.svelte";
  import LuaCode from "./LuaCode.svelte";

  interface Props {
    detail: PatchDetail;
    modNames: Record<string, string>;
    canMutate: boolean;
    /** Selects another patch (a Requires or Required by link). */
    onselect: (patchId: string) => void;
    /** Why stacking put this patch's code where it is at shared lines in the shown file. */
    stackNotes?: string[];
    /** The patch's record in the shown file, when it touches that file. */
    record?: PatchExecutionRecord | null;
  }

  let { detail, modNames, canMutate, onselect, stackNotes = [], record = null }: Props = $props();

  const POSITION = $derived({ at: t("mods.patch_inspector.pos_at"), before: t("mods.patch_inspector.pos_before"), after: t("mods.patch_inspector.pos_after") });
  const ON_FAILURE = $derived({
    warn: t("mods.patch_inspector.fail_warn"),
    skip_patch: t("mods.patch_inspector.fail_skip_patch"),
    skip_mod: t("mods.patch_inspector.fail_skip_mod"),
    abort: t("mods.patch_inspector.fail_abort"),
  });

  const title = $derived(qm(detail.name) ?? detail.patch_id);
  const named = $derived(
    loadOrder.simulation.status === "ready"
      ? loadOrder.simulation.data.conflicts.filter((c) => c.patch_a_id === detail.patch_id || c.patch_b_id === detail.patch_id)
      : [],
  );
  /** Info notes (`multi_match`) are not conflicts: shown as notes, with nothing to resolve. */
  const conflicts = $derived(named.filter((c) => !isNote(c)));
  const notes = $derived(named.filter(isNote));
  /** A conflict in plain words, with the mods and patches by name (as the mod's Patches tab says it). */
  function explain(c: DetectedConflict): string {
    const patchName = (id: string) => {
      if (id === detail.patch_id) return title;
      for (const mod of [c.mod_a_id, c.mod_b_id]) {
        const entry = mod ? patches.get(mod) : null;
        const p = entry?.status === "ready" ? entry.data.find((x) => x.patch_id === id) : undefined;
        if (p) return p.name ?? p.patch_id;
      }
      return id;
    };
    return explainConflict(c, { records: [], modName: (id) => modNames[id] ?? id, patchName });
  }
  /** The profile's fixes that change or name this patch. */
  const myFixes = $derived(fixes.forPatch(detail.patch_id, detail.mod_id));
  /** Compatibility mods that change this patch (§11.6). */
  const overrides = $derived(loadOrder.simulation.status === "ready" ? (loadOrder.simulation.data.overrides ?? []) : []);
  const compatMods = $derived(changedBy(overrides, detail.mod_id, detail.patch_id, record));
  /** What each compatibility mod's override does to this patch, when the simulation says. */
  const compatChanges = $derived(overrides.filter((o) => o.status === "applied" && namesPatch(o.target, detail.mod_id, detail.patch_id)));
  /** The other patches whose change this patch's code sits in or next to. */
  const tied = $derived(tiedTo(record));
  const tiedName = (within: string) => {
    const m = modOfName(within);
    return m ? (modNames[m] ?? m) : within;
  };
  const def = $derived(detail.definition);
  const kind = $derived("pattern" in def ? "Pattern" : "regex" in def ? "Regex" : "copy" in def ? "Copy" : "Module");
  const body = $derived("pattern" in def ? def.pattern : "regex" in def ? def.regex : null);
  const target = $derived.by(() => {
    const tgt = "pattern" in def ? def.pattern.target : "regex" in def ? def.regex.target : "copy" in def ? def.copy.target : def.module.before;
    return Array.isArray(tgt) ? tgt.join(", ") : (tgt ?? "");
  });
  /** How an `at` patch runs: one replacement or separate edits (§6.6). */
  const runsAs = $derived(runsAsValue(detail));
  /** Why it ran as it did in the shown file: a patch it needs, edits it skipped (D49, D64). */
  const runNotes = $derived(recordNotes(record));
  const facts = $derived([
    { label: t("mods.patch_inspector.mod"), value: modNames[detail.mod_id] ?? detail.mod_id },
    { label: t("mods.overview_tab.type"), value: kind },
    { label: t("mods.patch_inspector.target"), value: target, mono: true },
    ...(body ? [{ label: t("mods.patch_inspector.position"), value: POSITION[body.position] }] : []),
    ...(runsAs ? [{ label: t("mods.patch_inspector.runs_as"), value: runsAs }] : []),
    ...(body ? [{ label: t("mods.patch_inspector.times"), value: body.times == null ? t("mods.patch_inspector.every_match") : String(body.times) }] : []),
    { label: t("mods.patch_inspector.on_failure"), value: ON_FAILURE[(body?.on_failure ?? "warn") as keyof typeof ON_FAILURE] ?? t("mods.patch_inspector.fail_warn") },
    { label: t("mods.patch_inspector.priority"), value: String(detail.priority) },
    { label: t("mods.catalog_filters.source"), value: detail.source_file, mono: true },
    { label: t("mods.patch_inspector.id"), value: detail.patch_id, mono: true, copy: true },
  ]);

  let dialog = $state<null | { kind: "disable" | "enable"; others: PatchDetail[] }>(null);
  let dialogOpen = $state(false);
  let busy = $state(false);

  const fetch = (id: string) => call(commands.patchDetail(id), { expect: ["not_found"] }).catch(() => undefined);
  const nameOf = (d: PatchDetail) => qm(d.name) ?? d.patch_id;

  async function write(ids: string[], enabled: boolean) {
    await call(commands.patchSetEnabledMany(ids, enabled));
  }

  async function toggle() {
    busy = true;
    try {
      const disabling = !detail.disabled;
      const others = disabling
        ? await dependentsToDisable(detail.patch_id, fetch)
        : await requirementsToEnable(detail.patch_id, fetch);
      if (others.length === 0) {
        await write([detail.patch_id], !disabling).catch(() => {});
      } else {
        dialog = { kind: disabling ? "disable" : "enable", others };
        dialogOpen = true;
      }
    } finally {
      busy = false;
    }
  }

  const all = () => [detail.patch_id, ...(dialog?.others ?? []).map((d) => d.patch_id)];
</script>

<div class="inspector">
  <header class="head">
    <h3 class="title">{title}</h3>
    {#if detail.disabled}<Badge>{t("mods.patch_inspector.disabled_for_this_profile")}</Badge>{/if}
    {#if detail.replaces_patch_id}<Badge tone="info">{t("mods.patch_inspector.adjusted_copy")}</Badge>{/if}
    {#if myFixes.length > 0}<Badge tone="accent">{t("mods.patch_inspector.fixed_by_you")}</Badge>{/if}
    {#each compatMods as m (m)}<Badge tone="info">{t("mods.patches_tab.changed_by", { name: modNames[m] ?? m })}</Badge>{/each}
    {#each [...new Set(tied.map(tiedName))] as b (b)}<Badge>{t("mods.patch_inspector.tied_to", { name: b })}</Badge>{/each}
  </header>

  <KeyValueList label={t("mods.patch_inspector.patch_facts")} items={facts} />

  {#if conflicts.length > 0}
    <Section title={t("mods.patch_inspector.conflicts")}>
      <ul class="conflicts">
        {#each conflicts as c (c.id)}
          <li>
            <span>{explain(c)}</span>
            <Button size="sm" onclick={() => resolver.show(c.id)}>{t("common.resolve")}</Button>
          </li>
        {/each}
      </ul>
    </Section>
  {/if}

  {#if notes.length > 0}
    <Section title={t("mods.patch_inspector.notes")}>
      <ul class="conflicts" aria-label={t("mods.patch_inspector.notes_on_this_patch")}>
        {#each notes as c (c.id)}
          <li><span>{qm(c.description)}</span></li>
        {/each}
      </ul>
    </Section>
  {/if}

  {#if runNotes.length > 0}
    <Section title={t("mods.patch_inspector.in_this_file")}>
      <ul class="order" aria-label={t("mods.patch_inspector.how_it_ran_in_this")}>
        {#each runNotes as note, i (`${note}:${i}`)}<li>{note}</li>{/each}
      </ul>
    </Section>
  {/if}

  {#if myFixes.length > 0}
    <Section title={t("mods.patch_inspector.fixes")}>
      <ul class="conflicts" aria-label={t("mods.patch_inspector.fixes_on_this_patch")}>
        {#each myFixes as f (f.id)}
          {@const badge = badgeOf(f)}
          <li>
            <span><Badge tone={badge.tone}>{badge.text}</Badge> {qm(f.label)}</span>
          </li>
        {/each}
      </ul>
      <div class="actions">
        <Button size="sm" onclick={() => (patchView.view = "fixes")}>{t("mods.patch_inspector.see_in_fixes")}</Button>
      </div>
    </Section>
  {/if}

  {#if compatChanges.length > 0}
    <Section title={t("mods.patch_inspector.changed_by_other_mods")}>
      <ul class="order" aria-label={t("mods.patch_inspector.changes_by_compatibility_patches")}>
        {#each compatChanges as o, i (`${o.from_mod}:${i}`)}<li>{qm(o.detail)}</li>{/each}
      </ul>
    </Section>
  {/if}

  {#if body}
    <Section title={t("mods.patch_inspector.anchor")} description={t("mods.patch_inspector.the_lines_the_patch_looks")}>
      <Inset><LuaCode code={body.pattern} label={t("mods.patch_inspector.anchor")} /></Inset>
    </Section>
  {/if}
  {#if body?.payload}
    <Section title={t("mods.patch_inspector.payload")} description={t("mods.patch_inspector.the_code_it_adds_there")}>
      <Inset><LuaCode code={body.payload} label={t("mods.patch_inspector.payload")} /></Inset>
    </Section>
  {/if}

  <Section title={t("mods.patch_inspector.dependencies")}>
    {#each [[t("mods.load_order_tab.requires"), detail.requires], [t("mods.patch_inspector.required_by"), detail.required_by]] as const as [label, ids] (label)}
      <div class="deps">
        <span class="qm-muted">{label}</span>
        {#if ids.length === 0}
          <span>{t("common.none")}</span>
        {:else}
          <ul aria-label={label}>
            {#each ids as id (id)}
              <li><button type="button" class="link" onclick={() => onselect(id)}>{id}</button></li>
            {/each}
          </ul>
        {/if}
      </div>
    {/each}
  </Section>

  <Section title={t("mods.patch_inspector.order")}>
    <ul class="order">
      {#each detail.positions as p (p.target_file)}
        <li>{t("mods.patch_inspector.nth_in", { n: p.index + 1, count: p.count, file: p.target_file })}</li>
      {/each}
      {#if detail.declared_before.length > 0}<li>{t("mods.patch_inspector.runs_before", { patches: detail.declared_before.join(", ") })}</li>{/if}
      {#if detail.declared_after.length > 0}<li>{t("mods.patch_inspector.runs_after", { patches: detail.declared_after.join(", ") })}</li>{/if}
      {#each detail.profile_rules as r, i (i)}
        <li>{t("mods.patch_inspector.moved_by_you", { rules: [...(r.before ?? []).map((b) => t("mods.patch_inspector.before", { name: b })), ...(r.after ?? []).map((a) => t("mods.patch_inspector.after", { name: a }))].join(", ") })}</li>
      {/each}
    </ul>
  </Section>

  {#if stackNotes.length > 0}
    <Section title={t("mods.patch_inspector.shared_lines")}>
      <ul class="order" aria-label={t("mods.patch_inspector.shared_lines")}>
        {#each stackNotes as note, i (`${note}:${i}`)}<li>{note}</li>{/each}
      </ul>
    </Section>
  {/if}

  <div class="actions">
    <Button variant={detail.disabled ? "primary" : "secondary"} disabled={!canMutate || busy} onclick={toggle}>
      {detail.disabled ? t("common.enable") : t("mods.patch_inspector.disable_profile")}
    </Button>
  </div>
</div>

{#if dialog?.kind === "disable"}
  <CascadeDialog
    bind:open={dialogOpen}
    title={t("mods.patch_inspector.disable_title", { name: title })}
    message={t("mods.patch_inspector.disable_message", { name: title, count: dialog.others.length })}
    items={dialog.others.map(nameOf)}
    confirmLabel={t("mods.patch_inspector.disable_all", { count: dialog.others.length + 1 })}
    danger
    onconfirm={() => write(all(), false)}
  />
{:else if dialog?.kind === "enable"}
  <CascadeDialog
    bind:open={dialogOpen}
    title={t("mods.patch_inspector.enable_title", { name: title })}
    message={t("mods.patch_inspector.enable_message", { name: title, count: dialog.others.length })}
    items={dialog.others.map(nameOf)}
    confirmLabel={t("mods.patch_inspector.enable_required", { count: dialog.others.length })}
    alternateLabel={t("mods.patch_inspector.enable_only")}
    onconfirm={() => write(all(), true)}
    onalternate={() => write([detail.patch_id], true)}
  />
{/if}

<style>
  .inspector {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .title {
    margin: 0;
    font-size: var(--qm-text-16);
  }

  .deps {
    display: grid;
    grid-template-columns: 11ch 1fr;
    gap: var(--qm-space-2);
    padding: var(--qm-space-1) 0;
  }

  .deps ul,
  .order {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--qm-accent-text);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    text-decoration: underline;
    cursor: pointer;
  }

  .link:focus-visible {
    outline: none;
    box-shadow: var(--qm-focus-ring);
  }

  .conflicts {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .conflicts li {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--qm-space-1);
  }

  .actions {
    display: flex;
    gap: var(--qm-space-2);
  }
</style>
