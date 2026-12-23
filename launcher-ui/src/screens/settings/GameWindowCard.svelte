<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Button, FieldRow, Panel, Select, StencilHeading, TextField } from "../../components/ui";
  import { call, errorText } from "../../lib/api";
  import { commands, type WindowSettings } from "../../lib/bindings";
  import { EMPTY_WINDOW, parseWindowNumber, sameWindow, windowIsEmpty } from "../../lib/settings/window";
  import { app } from "../../lib/stores/app.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { installs } from "../../lib/stores/installs.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";

  type Tri = "" | "on" | "off";
  const tri = (v: boolean | null | undefined): Tri => (v === true ? "on" : v === false ? "off" : "");
  const bool = (t: Tri): boolean | null => (t === "on" ? true : t === "off" ? false : null);
  /** On, off, or whatever the game ships with (named, so the choice is clear). */
  const choices = (gameOn: boolean) => [
    { value: "" as Tri, label: t("settings.game_window_card.game_default_value", { value: gameOn ? t("common.on_lower") : t("common.off_lower") }) },
    { value: "on" as Tri, label: t("common.on") },
    { value: "off" as Tri, label: t("common.off") },
  ];
  const TYPES = $derived([
    { value: "", label: t("settings.game_window_card.game_default") },
    { value: "desktop", label: t("settings.game_window_card.desktop") },
    { value: "exclusive", label: t("settings.game_window_card.exclusive") },
  ]);

  const saved = $derived(app.settings?.window ?? EMPTY_WINDOW);
  let width = $state("");
  let height = $state("");
  let display = $state("");
  let fullscreen = $state<Tri>("");
  let fullscreenType = $state("");
  let borderless = $state<Tri>("");
  let resizable = $state<Tri>("");
  let vsync = $state<Tri>("");
  let sharp = $state<Tri>("");
  let busy = $state(false);

  function fill(w: WindowSettings) {
    width = w.width ? String(w.width) : "";
    height = w.height ? String(w.height) : "";
    display = w.display ? String(w.display) : "";
    fullscreen = tri(w.fullscreen);
    fullscreenType = w.fullscreen_type ?? "";
    borderless = tri(w.borderless);
    resizable = tri(w.resizable);
    vsync = tri(w.vsync);
    sharp = tri(w.sharp);
  }

  // The saved values fill the form when they load or change (Apply, Reset).
  $effect(() => {
    const w = saved;
    untrack(() => fill(w));
  });

  const draft = $derived<WindowSettings>({
    width: parseWindowNumber(width),
    height: parseWindowNumber(height),
    display: parseWindowNumber(display),
    fullscreen: bool(fullscreen),
    fullscreen_type: fullscreenType === "" ? null : fullscreenType,
    borderless: bool(borderless),
    resizable: bool(resizable),
    vsync: bool(vsync),
    sharp: bool(sharp),
  });
  const changed = $derived(!sameWindow(draft, saved));
  const blocked = $derived(
    !app.startupDone ? t("common.after_startup") : game.isBusy ? t("settings.game_window_card.close_game") : installs.blockReason(),
  );

  async function apply(next: WindowSettings) {
    if (busy) return;
    busy = true;
    try {
      const settings = await call(commands.windowSettingsSet(next), { expect: ["invalid_input"] });
      app.setSettings(settings);
      toasts.info(
        windowIsEmpty(next)
          ? t("settings.game_window_card.reset_done")
          : t("settings.game_window_card.saved"),
      );
    } catch (e) {
      toasts.error(t("settings.game_window_card.not_saved"), errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Panel class="settings-card">
  <StencilHeading level={2}>{t("settings.game_window_card.game_window")}</StencilHeading>
  <p class="qm-muted note">
    {t("settings.game_window_card.left_on_game_default_a")}
  </p>
  <div class="settings-fields">
    <FieldRow label={t("settings.game_window_card.window_size")} help={t("settings.game_window_card.size_help")}>
      <span class="size">
        <TextField class="number" label={t("settings.game_window_card.window_width")} hideLabel type="number" min="320" max="16384" placeholder="1280" bind:value={width} />
        <span aria-hidden="true">x</span>
        <TextField class="number" label={t("settings.game_window_card.window_height")} hideLabel type="number" min="320" max="16384" placeholder="720" bind:value={height} />
      </span>
    </FieldRow>
    <FieldRow label={t("settings.game_window_card.sharp")} help={t("settings.game_window_card.sharp_help")}>
      <Select label={t("settings.game_window_card.sharp")} hideLabel class="control-select" items={choices(false)} bind:value={sharp} />
    </FieldRow>
    <FieldRow label={t("settings.game_window_card.fullscreen")}>
      <Select label={t("settings.game_window_card.fullscreen")} hideLabel class="control-select" items={choices(false)} bind:value={fullscreen} />
    </FieldRow>
    <FieldRow label={t("settings.game_window_card.fullscreen_type")} help={t("settings.game_window_card.type_help")}>
      <Select label={t("settings.game_window_card.fullscreen_type")} hideLabel class="control-select" items={TYPES} bind:value={fullscreenType} />
    </FieldRow>
    <FieldRow label={t("settings.game_window_card.borderless_window")} help={t("settings.game_window_card.borderless_help")}>
      <Select label={t("settings.game_window_card.borderless_window")} hideLabel class="control-select" items={choices(true)} bind:value={borderless} />
    </FieldRow>
    <FieldRow label={t("settings.game_window_card.resizable_window")} help={t("settings.game_window_card.resizable_help")}>
      <Select label={t("settings.game_window_card.resizable_window")} hideLabel class="control-select" items={choices(false)} bind:value={resizable} />
    </FieldRow>
    <FieldRow label={t("settings.game_window_card.vsync")} help={t("settings.game_window_card.vsync_help")}>
      <Select label={t("settings.game_window_card.vsync")} hideLabel class="control-select" items={choices(true)} bind:value={vsync} />
    </FieldRow>
    <FieldRow label={t("settings.game_window_card.monitor")} help={t("settings.game_window_card.monitor_help")}>
      <TextField class="number" label={t("settings.game_window_card.monitor")} hideLabel type="number" min="1" max="16" placeholder="1" bind:value={display} />
    </FieldRow>
  </div>
  <div class="row">
    <Button variant="primary" size="sm" disabled={!changed || busy || blocked !== null} title={blocked ?? undefined} onclick={() => apply(draft)}>
      {t("common.apply")}
    </Button>
    <Button size="sm" variant="ghost" disabled={windowIsEmpty(saved) || busy || blocked !== null} title={blocked ?? undefined} onclick={() => apply(EMPTY_WINDOW)}>
      {t("settings.game_window_card.use_game_values")}
    </Button>
    {#if blocked}<span class="qm-muted note">{blocked}</span>{/if}
  </div>
</Panel>

<style>
  .note {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .size {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }
</style>
