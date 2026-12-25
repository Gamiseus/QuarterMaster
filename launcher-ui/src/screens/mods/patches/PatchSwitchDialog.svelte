<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { loadOrder } from "../../../lib/stores/loadorder.svelte";
  import { patchSwitch } from "../../../lib/stores/patchswitch.svelte";
  import CascadeDialog from "./CascadeDialog.svelte";

  // One for the window: every switch of a patch asks through it.
  const q = $derived(patchSwitch.question);
  const items = $derived((q?.others ?? []).map((d) => qm(d.name) ?? d.patch_id));

  // The switches follow the data again once a change's new simulation is in (and the lists read from it).
  $effect(() => {
    if (loadOrder.simulation.status !== "ready" || patchSwitch.writing > 0) return;
    const timer = setTimeout(() => patchSwitch.settle(), 500);
    return () => clearTimeout(timer);
  });
</script>

{#if q && !q.enabled}
  <CascadeDialog
    bind:open={patchSwitch.asking}
    title={t("mods.patch_inspector.disable_title", { name: q.name })}
    message={t("mods.patch_inspector.disable_message", { name: q.name, count: q.others.length })}
    {items}
    confirmLabel={t("mods.patch_inspector.disable_all", { count: q.others.length + q.ids.length })}
    danger
    onconfirm={() => patchSwitch.answer(true)}
  />
{:else if q}
  <CascadeDialog
    bind:open={patchSwitch.asking}
    title={t("mods.patch_inspector.enable_title", { name: q.name })}
    message={t("mods.patch_inspector.enable_message", { name: q.name, count: q.others.length })}
    {items}
    confirmLabel={t("mods.patch_inspector.enable_required", { count: q.others.length })}
    alternateLabel={q.ids.length === 1 ? t("mods.patch_inspector.enable_only") : t("mods.patch_inspector.enable_only_these")}
    onconfirm={() => patchSwitch.answer(true)}
    onalternate={() => patchSwitch.answer(false)}
  />
{/if}
