<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { FieldRow, Panel, Select, StencilHeading, Switch } from "../../components/ui";
  import type { LaunchMethod, SettingsPatch } from "../../lib/bindings";
  import { app } from "../../lib/stores/app.svelte";

  const METHODS: { value: LaunchMethod; label: string }[] = $derived([
    { value: "steam_url", label: t("common.launch_steam") },
    { value: "direct_exe", label: t("common.launch_direct") },
  ]);

  const s = $derived(app.settings);
  const disabled = $derived(!app.startupDone || !s);

  function save(patch: Partial<SettingsPatch>) {
    app.updateSettings(patch).catch(() => {});
  }
</script>

<Panel class="settings-card">
  <StencilHeading level={2}>{t("settings.launch_card.launch")}</StencilHeading>
  <div>
    <FieldRow label={t("settings.launch_card.start_the_game_with")} help={t("settings.launch_card.method_help")}>
      <Select
        class="control-select"
        label={t("settings.launch_card.start_the_game_with")}
        hideLabel
        items={METHODS}
        {disabled}
        bind:value={() => s?.default_launch_method, (v) => v && v !== s?.default_launch_method && save({ default_launch_method: v })}
      />
    </FieldRow>
    <!-- Both apply to every profile. The console window opens only in debug mode. -->
    <FieldRow
      label={t("settings.launch_card.debug_mode")}
      help={t("settings.launch_card.debug_help")}
    >
      <Switch
        label={t("settings.launch_card.debug_mode")}
        hideLabel
        {disabled}
        bind:checked={() => s?.debug_mode ?? false, (v) => save({ debug_mode: v })}
      />
    </FieldRow>
    <FieldRow
      label={t("settings.launch_card.developer_commands")}
      help={t("settings.launch_card.dev_help")}
    >
      <Switch
        label={t("settings.launch_card.developer_commands")}
        hideLabel
        {disabled}
        bind:checked={() => s?.dev_commands ?? false, (v) => save({ dev_commands: v })}
      />
    </FieldRow>
  </div>
</Panel>
