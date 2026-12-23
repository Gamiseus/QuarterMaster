<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import { formatBytes } from "../../lib/saves/format";
  import { Badge, Button, FieldRow, Panel, Select, StencilHeading, Switch } from "../../components/ui";
  import type { ColourVision } from "../../lib/settings/cvd";
  import { normalizeTheme, THEMES, type Theme } from "../../lib/settings/form";
  import { TEXT_SCALE_MAX, TEXT_SCALE_MIN, TEXT_SCALE_STEP, clampScale, scaledSize } from "../../lib/settings/typescale";
  import { cssVars } from "../../lib/actions/cssVars";
  import { app } from "../../lib/stores/app.svelte";
  import { languages } from "../../lib/stores/languages.svelte";

  const THEME_LABELS: Record<Theme, () => string> = {
    system: () => t("settings.appearance_card.theme_system"),
    dark: () => t("settings.appearance_card.theme_dark"),
    light: () => t("settings.appearance_card.theme_light"),
    graphite: () => t("settings.appearance_card.theme_graphite"),
    black: () => t("settings.appearance_card.theme_black"),
    midnight: () => t("settings.appearance_card.theme_midnight"),
    paper: () => t("settings.appearance_card.theme_paper"),
    desert: () => t("settings.appearance_card.theme_desert"),
  };
  const THEME_ITEMS = $derived(THEMES.map((th) => ({ value: th.value as Theme, label: THEME_LABELS[th.value]() })));

  const VISIONS: { value: ColourVision; label: string; description: string }[] = $derived([
    { value: "standard", label: t("settings.appearance_card.vision_standard"), description: t("settings.appearance_card.vision_standard_text") },
    { value: "deutan", label: t("settings.appearance_card.vision_deutan"), description: t("settings.appearance_card.vision_deutan_text") },
    { value: "protan", label: t("settings.appearance_card.vision_protan"), description: t("settings.appearance_card.vision_protan_text") },
    { value: "tritan", label: t("settings.appearance_card.vision_tritan"), description: t("settings.appearance_card.vision_tritan_text") },
    { value: "mono", label: t("settings.appearance_card.vision_mono"), description: t("settings.appearance_card.vision_mono_text") },
  ]);

  /** Each language in its own name; "" follows Windows. */
  const languageItems = $derived([
    { value: "", label: t("settings.appearance_card.language_system") },
    { value: "en", label: "English" },
    ...languages.list.map((l) => ({
      value: l.code,
      label: l.installed ? l.name : t("languages.to_download", { name: l.name, size: formatBytes(l.download) }),
    })),
  ]);
  const inUse = $derived(languages.list.find((l) => l.code === s?.language_used));
  const missing = $derived(languages.list.find((l) => l.code === s?.language_missing));
  // Again when the language changes: a pack can arrive in the background.
  $effect(() => {
    void s?.language_used;
    untrack(() => languages.load().catch(() => {}));
  });

  const s = $derived(app.settings);
  const disabled = $derived(!app.startupDone || !s);
  const theme = $derived(normalizeTheme(s?.theme ?? "system"));
  const vision = $derived((s?.color_vision ?? "standard") as ColourVision);
  const visionHelp = $derived(VISIONS.find((v) => v.value === vision)?.description ?? "");

  /** The slider moves freely; the value is saved when it settles (change), not on every step. */
  let draftScale = $state<number | null>(null);
  const scale = $derived(draftScale ?? clampScale(s?.text_scale ?? 1));
  const percent = $derived(Math.round(scale * 1000) / 10);

  function save(patch: Parameters<typeof app.updateSettings>[0]) {
    app.updateSettings(patch).catch(() => {});
  }

  function pickTheme(v: Theme | undefined) {
    if (v && v !== s?.theme) save({ theme: v });
  }

  function pickLanguage(v: string | undefined) {
    if (v !== undefined && v !== (s?.language ?? "")) languages.pick(v).catch(() => {});
  }

  function pickVision(v: ColourVision | undefined) {
    if (v && v !== vision) save({ color_vision: v });
  }

  function commitScale() {
    if (draftScale === null) return;
    const next = clampScale(draftScale);
    draftScale = null;
    if (next !== s?.text_scale) save({ text_scale: next });
  }
</script>

<Panel class="settings-card">
  <StencilHeading level={2}>{t("settings.appearance_card.title")}</StencilHeading>
  <div class="settings-fields">
    <div>
    <FieldRow label={t("settings.appearance_card.language")} help={t("settings.appearance_card.language_help")}>
      <div class="language">
        <Select class="control-select" label={t("settings.appearance_card.language")} hideLabel items={languageItems} disabled={disabled || languages.downloading !== null} bind:value={() => s?.language ?? "", pickLanguage} />
        <div class="pack">
          {#if languages.downloading}
            <span class="qm-muted" role="status">{t("languages.downloading", { name: languages.downloading })}</span>
          {:else if missing}
            <Button size="sm" onclick={() => languages.pick(s?.language ?? "").catch(() => {})} {disabled}>
              {t("languages.download", { name: missing.name, size: formatBytes(missing.download) })}
            </Button>
          {/if}
          <Button size="sm" variant="ghost" {disabled} onclick={() => languages.add().catch(() => {})}>{t("languages.add")}</Button>
          {#if inUse}
            <Button size="sm" variant="ghost" {disabled} onclick={() => languages.remove(inUse.code).catch(() => {})}>{t("languages.remove")}</Button>
          {/if}
        </div>
        {#if inUse?.authors.length}
          <span class="qm-muted">{t("languages.by", { names: inUse.authors.join(", ") })}</span>
        {/if}
      </div>
    </FieldRow>
    <FieldRow label={t("settings.appearance_card.theme")} help={t("settings.appearance_card.theme_help")}>
      <Select class="control-select" label={t("settings.appearance_card.theme")} hideLabel items={THEME_ITEMS} {disabled} bind:value={() => theme, pickTheme} />
    </FieldRow>
    <FieldRow label={t("settings.appearance_card.high_contrast")} help={t("settings.appearance_card.high_contrast_help")}>
      <Switch
        label={t("settings.appearance_card.high_contrast")}
        hideLabel
        {disabled}
        bind:checked={() => s?.high_contrast ?? false, (v) => save({ high_contrast: v })}
      />
    </FieldRow>
    <!-- One row, like the other settings: the list of modes is in the select, and the
         samples show the mode in use, since a pick applies at once. -->
    <FieldRow class="vision-row" label={t("settings.appearance_card.colour_vision")} help={visionHelp}>
      <Select class="control-select" label={t("settings.appearance_card.colour_vision")} hideLabel items={VISIONS} {disabled} bind:value={() => vision, pickVision} />
    </FieldRow>
    <div class="samples" data-cvd-preview={vision} aria-label={t("settings.appearance_card.samples")}>
      <Badge tone="ok">{t("settings.appearance_card.sample_ok")}</Badge>
      <Badge tone="warn">{t("settings.appearance_card.sample_check")}</Badge>
      <Badge tone="danger">{t("settings.appearance_card.sample_problem")}</Badge>
      <Badge tone="info">{t("settings.appearance_card.sample_info")}</Badge>
    </div>
    </div>
    <div>
    <FieldRow label={t("settings.appearance_card.text_size")} help={t("settings.appearance_card.text_size_help")}>
      <div class="scale">
        <input
          id="qm-text-scale"
          type="range"
          aria-label={t("settings.appearance_card.text_size")}
          min={TEXT_SCALE_MIN}
          max={TEXT_SCALE_MAX}
          step={TEXT_SCALE_STEP}
          value={scale}
          aria-valuetext="{percent}%"
          {disabled}
          oninput={(e) => (draftScale = Number(e.currentTarget.value))}
          onchange={commitScale}
        />
        <output class="value" for="qm-text-scale">{percent}%</output>
      </div>
    </FieldRow>
    <!-- The sample uses the sizes the slider would give, before it is saved. -->
    <div
      class="sample"
      aria-hidden="true"
      use:cssVars={{
        "--sample-20": `${scaledSize(20, scale)}px`,
        "--sample-14": `${scaledSize(14, scale)}px`,
        "--sample-12": `${scaledSize(12, scale)}px`,
      }}
    >
      <span class="qm-stencil sample-heading">{t("settings.appearance_card.sample_heading")}</span>
      <span class="sample-body">{t("settings.appearance_card.sample_body")}</span>
      <span class="qm-muted sample-small">{t("settings.appearance_card.sample_small")}</span>
    </div>
    </div>
  </div>
</Panel>

<style>
  /* The samples close the Colour vision row, so the row's own line goes. */
  :global(.qm-field-row.vision-row) {
    padding-bottom: 0;
    border-bottom: 0;
  }

  /* The buttons go under the select, so it lines up with the ones below. */
  .language {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: var(--qm-space-1);
  }

  .samples {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1);
    padding: var(--qm-space-2) 0 var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
  }

  .scale {
    display: grid;
    grid-template-columns: 1fr 6ch;
    align-items: center;
    gap: var(--qm-space-2);
    width: calc(var(--qm-detail-w) * 0.5);
    max-width: 100%;
  }

  .scale input {
    width: 100%;
    accent-color: var(--qm-accent);
  }

  .value {
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .sample {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--qm-space-1) var(--qm-space-3);
    margin-top: var(--qm-space-2);
    padding: var(--qm-space-2) var(--qm-space-3);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
  }

  .sample .sample-heading {
    font-size: var(--sample-20);
  }

  .sample .sample-body {
    font-size: var(--sample-14);
  }

  .sample .sample-small {
    font-size: var(--sample-12);
  }
</style>
