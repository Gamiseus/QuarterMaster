<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Select } from "../../../components/ui";
  import { app } from "../../../lib/stores/app.svelte";
  import { updates, type AutoUpdateChoice } from "../../../lib/stores/updates.svelte";

  interface Props {
    modId: string;
  }

  let { modId }: Props = $props();

  const CHOICES: { value: AutoUpdateChoice; label: string }[] = $derived([
    { value: "default", label: t("profiles.manage_profiles_dialog.use_default") },
    { value: "always", label: t("mods.auto_update_field.always") },
    { value: "never", label: t("mods.auto_update_field.never") },
  ]);

  const choice = $derived(updates.choiceFor(modId));
  const globalAuto = $derived(app.settings?.auto_install_updates ?? false);

  function pick(v: string) {
    const next = CHOICES.find((c) => c.value === v)?.value;
    if (next && next !== choice) updates.setChoice(modId, next).catch(() => {});
  }
</script>

<!-- This mod's own choice; "Use default" follows Settings > Updates. -->
<div class="auto">
  <Select
    class="auto-select"
    label={t("mods.auto_update_field.update_this_mod_automatically")}
    items={CHOICES}
    disabled={!app.startupDone || !app.settings}
    bind:value={() => choice, pick}
  />
  {#if choice === "default"}
    <span class="qm-muted hint">{globalAuto ? t("mods.auto_update_field.default_auto") : t("mods.auto_update_field.default_ask")}</span>
  {/if}
</div>

<style>
  .auto {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--qm-space-2) var(--qm-space-3);
  }

  .auto :global(.auto-select) {
    width: calc(var(--qm-detail-w) * 0.6);
  }

  .hint {
    padding-bottom: var(--qm-space-2);
    font-size: var(--qm-text-12);
  }
</style>
