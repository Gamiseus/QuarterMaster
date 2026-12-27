<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Badge, Heading, Switch } from "../../../components/ui";
  import ModName from "../../../components/ModName.svelte";
  import type { PatchExecutionRecord } from "../../../lib/bindings";
  import { recordState, stateBadge } from "../../../lib/patches/state";
  import { patchSwitch } from "../../../lib/stores/patchswitch.svelte";

  interface Props {
    /** The file's patch records, in application order. */
    records: PatchExecutionRecord[];
    selected: string | null;
    modNames: Record<string, string>;
    canMutate: boolean;
    onselect: (patchId: string) => void;
  }

  let { records, selected, modNames, canMutate, onselect }: Props = $props();

  let list = $state<HTMLElement>();
  // The picked patch is brought into view (a click in the code, a link from elsewhere).
  $effect(() => {
    const id = selected;
    void records;
    if (!id || !list) return;
    list.querySelector<HTMLElement>(`[data-patch="${CSS.escape(id)}"]`)?.scrollIntoView?.({ block: "nearest" });
  });
</script>

<section class="patch-list">
  <div class="qm-band"><Heading level={3}>{t("mods.patch_strip.patches_in_application_order")}</Heading></div>
  <ol aria-label={t("mods.patch_strip.patches_in_application_order")} title={t("mods.patch_strip.patches_in_this_file_in")} bind:this={list}>
    {#each records as r, i (r.patch_id)}
      {@const name = qm(r.patch_name) || r.patch_id}
      {@const state = recordState(r)}
      {@const on = patchSwitch.isOn(r.patch_id, state !== "disabled")}
      {@const badge = stateBadge(on ? state : "disabled")}
      <li class={{ selected: r.patch_id === selected, off: !on }} data-patch={r.patch_id}>
        <Switch checked={on} label={t("mods.mod_row.enable", { name })} hideLabel disabled={!canMutate} onCheckedChange={(v: boolean) => patchSwitch.set([r.patch_id], name, v)} />
        <span class="n" aria-hidden="true">{i + 1}</span>
        <button type="button" aria-pressed={r.patch_id === selected} onclick={() => onselect(r.patch_id)}>
          <span class="name">{name}</span>
          <span class="sub">
            <ModName id={r.mod_id} name={modNames[r.mod_id] ?? r.mod_id} />
            <!-- The group its author filed it under, when it has one. -->
            {#if r.group}<span data-testid="chip-group">{r.group}</span>{/if}
            {#if !on || state !== "applied"}<Badge tone={badge.tone}>{badge.label}</Badge>{/if}
          </span>
        </button>
      </li>
    {/each}
  </ol>
</section>

<style>
  .patch-list {
    display: flex;
    flex: none;
    flex-direction: column;
    max-height: 45%;
    border-bottom: 1px solid var(--qm-border);
  }

  ol {
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: flex-start;
    gap: var(--qm-space-3);
    padding: 0 var(--qm-space-4) 0 var(--qm-space-3);
  }

  li + li {
    border-top: 1px solid var(--qm-border);
  }

  li > :global(:first-child) {
    padding-top: 7px;
  }

  li:hover {
    background: var(--qm-hover);
  }

  li.selected {
    background: var(--qm-raised);
  }

  button {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    padding: 5px 0;
    border: 0;
    background: none;
    color: var(--qm-text);
    font: inherit;
    font-size: var(--qm-text-13);
    text-align: left;
  }

  .n {
    min-width: 1.4em;
    padding-top: 5px;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-13);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .name {
    overflow-wrap: anywhere;
  }

  .off .name {
    color: var(--qm-text-muted);
  }

  .sub {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--qm-space-3);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }
</style>
