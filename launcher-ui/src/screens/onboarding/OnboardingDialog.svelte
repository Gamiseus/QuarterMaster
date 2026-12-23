<script lang="ts">
  import RichText from "../../components/ui/RichText.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Button, Dialog, RadioGroup, Skeleton } from "../../components/ui";
  import type { DetectedPaths, LaunchMethod } from "../../lib/bindings";
  import { formatBytes } from "../../lib/saves/format";
  import { nextStep, ONBOARDING_STEPS, pathsPatch, prevStep, type OnboardingStep, type PathKey } from "../../lib/settings/form";
  import { app } from "../../lib/stores/app.svelte";
  import { languages } from "../../lib/stores/languages.svelte";
  import { setup } from "../../lib/stores/setup.svelte";
  import PathField from "../settings/PathField.svelte";

  const STEP_TITLES: Record<OnboardingStep, () => string> = {
    language: () => t("settings.appearance_card.language"),
    game: () => t("onboarding.onboarding_dialog.step_game"),
    workspace: () => t("onboarding.onboarding_dialog.step_workspace"),
    launch: () => t("onboarding.onboarding_dialog.step_launch"),
  };
  const GAME_FIELDS: { key: Exclude<PathKey, "workspace_mods_dir">; label: string; kind: "exe" | "dir" }[] = $derived([
    { key: "game_exe_path", label: t("common.game_exe"), kind: "exe" },
    { key: "save_dir_path", label: t("common.save_folder"), kind: "dir" },
  ]);
  const METHODS: { value: LaunchMethod; label: string; description: string }[] = $derived([
    { value: "steam_url", label: t("common.launch_steam"), description: t("onboarding.onboarding_dialog.steam_text") },
    { value: "direct_exe", label: t("common.launch_direct"), description: t("onboarding.onboarding_dialog.direct_text") },
  ]);

  let step = $state<OnboardingStep>("language");
  /** The installer asked for the language, and its pack is here: no need to ask again. */
  let languageAsked = $state(false);
  /** The languages are known, so the first step is. */
  let ready = $state(false);
  const steps = $derived(languageAsked ? ONBOARDING_STEPS.slice(1) : ONBOARDING_STEPS);
  let language = $state("en");
  /** English and every pack, each in its own name. */
  const languageItems = $derived([
    { value: "en", label: "English" },
    ...languages.list.map((l) => ({
      value: l.code,
      label: l.name,
      description: l.installed ? undefined : t("onboarding.onboarding_dialog.language_download", { size: formatBytes(l.download) }),
    })),
  ]);
  let found = $state<DetectedPaths | null>(null);
  let draft = $state<Record<PathKey, string | null>>({ game_exe_path: null, save_dir_path: null, workspace_mods_dir: null });
  /** The folder QuarterMaster suggests for the workspace, beside the program. */
  let suggested = $state<string | null>(null);
  let method = $state<LaunchMethod>("direct_exe");
  let busy = $state(false);
  /** Closed here while the "done" answer is on its way, so the dialog never flickers back. */
  let dismissed = $state(false);
  let started = false;

  // Earlier data in AppData is offered first: taking it over makes this setup unnecessary.
  const shown = $derived(
    app.startupDone && app.settings?.first_run_completed === false && !dismissed && setup.legacyChecked && setup.legacy === null,
  );

  async function askLanguage() {
    await languages.load().catch(() => {});
    const s = app.settings;
    // Without another language to pick there is nothing to ask.
    languageAsked = languages.list.length === 0 || (!!s?.language && !s.language_missing);
    if (languageAsked) step = "game";
    else language = s?.language_missing ?? s?.language_used ?? "en";
    ready = true;
  }

  /** Next: on the language step, the language comes first, so the rest is in it. */
  async function next() {
    if (step === "language") {
      busy = true;
      try {
        await languages.pick(language);
      } catch {
        // call() said why; English, or trying again, goes on from here.
        return;
      } finally {
        busy = false;
      }
    }
    step = nextStep(step);
  }

  async function detect() {
    const s = app.settings;
    draft = { game_exe_path: s?.game_exe_path ?? null, save_dir_path: s?.save_dir_path ?? null, workspace_mods_dir: s?.workspace_mods_dir ?? null };
    try {
      const d = await app.autoDetect();
      found = d;
      for (const f of GAME_FIELDS) draft[f.key] = d[f.key] ?? draft[f.key];
      suggested = d.workspace_mods_dir;
      draft.workspace_mods_dir = draft.workspace_mods_dir ?? d.workspace_mods_dir;
      method = d.is_steam ? "steam_url" : "direct_exe";
    } catch {
      // call() reported it; the user can still pick the folders by hand.
      found = { game_exe_path: null, save_dir_path: null, workspace_mods_dir: null, library_dir_path: "", is_steam: false, game_version: null };
    }
  }

  /** One field's Auto-detect: looks again and returns what was found for it. */
  async function detectOne(key: PathKey): Promise<string | null> {
    const d = await app.autoDetect();
    if (key === "game_exe_path") method = d.is_steam ? "steam_url" : "direct_exe";
    return d[key];
  }

  $effect(() => {
    if (shown && !started) {
      started = true;
      untrack(() => {
        void askLanguage();
        void detect();
      });
    }
  });

  async function finish() {
    if (!app.settings || busy) return;
    busy = true;
    try {
      await app.completeOnboarding({ ...pathsPatch(draft, app.settings), default_launch_method: method });
    } catch {
      // A rejected path (shown by call()) keeps the dialog open to fix it.
    } finally {
      busy = false;
    }
  }

  /** Set up later, Escape or Close: onboarding is done with nothing changed. */
  function later() {
    dismissed = true;
    app.completeOnboarding({}).catch(() => {});
  }
</script>

<Dialog
  bind:open={() => shown, (v) => !v && later()}
  title={t("onboarding.onboarding_dialog.welcome_to_quartermaster")}
  description={t("onboarding.onboarding_dialog.three_quick_steps_to_get")}
  size="lg"
  explicitClose
>
  <div class="steps">
    {#if !ready}
      <Skeleton lines={5} />
    {:else}
    <p class="qm-muted count">{t("onboarding.onboarding_dialog.step_of", { step: steps.indexOf(step) + 1, total: steps.length })}</p>
    <h3 class="step-title">{STEP_TITLES[step]()}</h3>
    {#if step === "language"}
      <p class="qm-muted intro">{t("onboarding.onboarding_dialog.language_intro")}</p>
      <RadioGroup label={t("settings.appearance_card.language")} hideLabel items={languageItems} bind:value={language} />
      {#if languages.downloading}
        <p class="qm-muted intro" role="status">{t("languages.downloading", { name: languages.downloading })}</p>
      {/if}
    {:else if step === "game"}
      {#if !found}
        <div aria-busy="true" aria-label={t("onboarding.onboarding_dialog.looking_for_the_game")}><Skeleton lines={5} /></div>
      {:else}
        <p class="qm-muted intro">
          {#if found.game_exe_path}
            {found.game_version ? t("onboarding.onboarding_dialog.found_version", { version: found.game_version }) : t("onboarding.onboarding_dialog.found")}
          {:else}
            <RichText key="onboarding.onboarding_dialog.not_found" />
          {/if}
        </p>
        {#each GAME_FIELDS as f (f.key)}
          <PathField
            label={f.label}
            kind={f.kind}
            value={draft[f.key]}
            highlightDetect
            detect={() => detectOne(f.key)}
            onchange={(p) => (draft[f.key] = p)}
          />
        {/each}
      {/if}
    {:else if step === "workspace"}
      <p class="intro">
        <RichText key="onboarding.onboarding_dialog.workspace_intro" />
      </p>
      <PathField label={t("onboarding.onboarding_dialog.workspace_mods_folder")} kind="dir" value={draft.workspace_mods_dir} onchange={(p) => (draft.workspace_mods_dir = p)}>
        {#snippet actions()}
          <Button
            size="sm"
            variant="ghost"
            disabled={suggested === null || draft.workspace_mods_dir === suggested}
            onclick={() => (draft.workspace_mods_dir = suggested)}
          >
            {t("onboarding.onboarding_dialog.use_suggested")}
          </Button>
        {/snippet}
      </PathField>
      <ul class="qm-muted notes">
        <li>{t("onboarding.onboarding_dialog.the_suggested_folder_sits_beside")}</li>
        <li>{t("onboarding.onboarding_dialog.already_have_a_folder_of")}</li>
      </ul>
    {:else}
      <p class="qm-muted intro">
        {t("onboarding.onboarding_dialog.this_is_how_the_launch")}
      </p>
      <RadioGroup label={t("onboarding.onboarding_dialog.default_launch_method")} items={METHODS} bind:value={method} />
    {/if}
    {/if}
  </div>
  {#snippet footer()}
    <Button variant="ghost" class="later" disabled={busy} onclick={later}>{t("onboarding.onboarding_dialog.set_up_later")}</Button>
    {#if step !== steps[0]}
      <Button disabled={busy} onclick={() => (step = prevStep(step))}>{t("common.back")}</Button>
    {/if}
    <!-- One button for Next and Finish, so focus stays on it when the last step opens. -->
    <Button
      variant="primary"
      disabled={busy || !ready || (step !== "language" && !found)}
      onclick={() => (step === "launch" ? void finish() : void next())}
    >
      {step === "launch" ? t("common.finish") : t("common.next")}
    </Button>
  {/snippet}
</Dialog>

<style>
  .steps {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .count {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .step-title {
    margin: 0;
    font-size: var(--qm-text-16);
    font-weight: 600;
  }

  .intro {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .notes {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    margin: 0;
    padding-left: var(--qm-space-4);
    font-size: var(--qm-text-12);
  }


  :global(.qm-dialog .later) {
    margin-right: auto;
  }
</style>
