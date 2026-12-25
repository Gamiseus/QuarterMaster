<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "../../../lib/i18n.svelte";
  import { Badge, Switch } from "../../../components/ui";
  import ModName from "../../../components/ModName.svelte";
  import type { PatchState } from "../../../lib/bindings";
  import { stateBadge } from "../../../lib/patches/state";
  import { patchSwitch } from "../../../lib/stores/patchswitch.svelte";

  interface Props {
    n: number;
    id: string;
    name: string;
    modId: string;
    modName: string;
    state: PatchState | null;
    canMutate: boolean;
    selected?: boolean;
    /** The name is a button that picks the patch. */
    onpick?: () => void;
    /** Before the number: the grip. */
    start?: Snippet;
    /** After the mod: why it runs where it does. */
    note?: Snippet;
    /** After the state: the buttons that move it. */
    end?: Snippet;
  }

  let { n, id, name, modId, modName, state, canMutate, selected = false, onpick, start, note, end }: Props = $props();

  const on = $derived(patchSwitch.isOn(id, state !== "disabled"));
  const badge = $derived(state ? stateBadge(on ? state : "disabled") : null);
</script>

<!-- One patch in a list of the order they run in. -->
<div class={["patch-row", { selected, off: !on, grip: start }]}>
  {#if start}{@render start()}{/if}
  <span class="n">{n}</span>
  <Switch checked={on} label={t("mods.mod_row.enable", { name })} hideLabel disabled={!canMutate} onCheckedChange={(v: boolean) => patchSwitch.set([id], name, v)} />
  <button type="button" class="name" title={name} aria-pressed={selected} onclick={onpick}>{name}</button>
  <span class="about">
    <ModName id={modId} name={modName} class="mod" />
    <span class="note">{@render note?.()}</span>
  </span>
  {#if badge}<Badge tone={badge.tone}>{badge.label}</Badge>{:else}<span></span>{/if}
  <span class="end">{@render end?.()}</span>
</div>

<style>
  .patch-row {
    display: grid;
    grid-template-columns: 3ch auto minmax(0, 5fr) minmax(0, 5fr) minmax(0, 5fr) minmax(5em, auto) auto;
    align-items: center;
    gap: 0 var(--qm-space-3);
    min-height: calc(var(--qm-row-h) + 4px);
    padding: 0 var(--qm-space-2) 0 var(--qm-space-4);
    border-bottom: 1px solid var(--qm-border);
    font-size: var(--qm-text-13);
  }

  .patch-row.grip {
    grid-template-columns: 16px 3ch auto minmax(0, 5fr) minmax(0, 5fr) minmax(0, 5fr) minmax(5em, auto) auto;
  }

  .patch-row:hover {
    background: var(--qm-hover);
  }

  .patch-row.selected {
    background: var(--qm-raised);
  }

  .off :is(.name, .n) {
    color: var(--qm-text-muted);
  }

  .n {
    color: var(--qm-text-muted);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .name {
    min-width: 0;
    padding: var(--qm-space-1) 0;
    border: 0;
    background: none;
    color: var(--qm-text);
    font: inherit;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .name:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .about {
    display: contents;
  }

  .note {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 var(--qm-space-3);
    min-width: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .end {
    display: flex;
  }

  /* No room for a line of columns: the note goes under the name. */
  @container (max-width: 72em) {
    .patch-row,
    .patch-row.grip {
      grid-template-columns: 3ch auto minmax(0, 1fr) minmax(0, 1fr) auto auto;
      padding-block: 2px;
    }

    .patch-row.grip {
      grid-template-columns: 16px 3ch auto minmax(0, 1fr) minmax(0, 1fr) auto auto;
    }

    .note {
      grid-row: 2;
      grid-column: 3 / -1;
    }

    .grip .note {
      grid-column: 4 / -1;
    }

    .note:empty {
      display: none;
    }
  }

  /* Nor for two names side by side: the mod goes under its patch, and the note beside it. */
  @container (max-width: 52em) {
    .patch-row {
      grid-template-columns: 3ch auto minmax(0, 1fr) auto auto;
    }

    .patch-row.grip {
      grid-template-columns: 16px 3ch auto minmax(0, 1fr) auto auto;
    }

    .about {
      display: flex;
      flex-wrap: wrap;
      grid-row: 2;
      grid-column: 3 / -1;
      gap: 0 var(--qm-space-4);
      min-width: 0;
    }

    .grip .about {
      grid-column: 4 / -1;
    }
  }
</style>
