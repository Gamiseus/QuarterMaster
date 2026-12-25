<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { FieldRow, Select } from "../../../components/ui";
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
<FieldRow
  label={t("mods.auto_update_field.update_this_mod_automatically")}
  help={choice !== "default" ? undefined : globalAuto ? t("mods.auto_update_field.default_auto") : t("mods.auto_update_field.default_ask")}
>
  <Select
    label={t("mods.auto_update_field.update_this_mod_automatically")}
    hideLabel
    items={CHOICES}
    disabled={!app.startupDone || !app.settings}
    bind:value={() => choice, pick}
  />
</FieldRow>
