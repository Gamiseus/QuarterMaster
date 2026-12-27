<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { call } from "../lib/api";
  import { commands, type IssueArea, type IssueReportResult } from "../lib/bindings";
  import { openExternal } from "../lib/external";
  import { app } from "../lib/stores/app.svelte";
  import { setup } from "../lib/stores/setup.svelte";
  import { Button, Checkbox, Dialog, RichText, Select, TextField } from "./ui";

  // The report itself is made in English by the service from the area's value, not these labels.
  const AREAS: { value: IssueArea; label: string; description: string }[] = $derived([
    { value: "launcher", label: t("components.report_issue_dialog.area_launcher"), description: t("components.report_issue_dialog.area_launcher_text") },
    { value: "loader", label: t("components.report_issue_dialog.area_loader"), description: t("components.report_issue_dialog.area_loader_text") },
    { value: "mod", label: t("components.report_issue_dialog.area_mod"), description: t("components.report_issue_dialog.area_mod_text") },
    { value: "other", label: t("components.report_issue_dialog.area_other"), description: t("components.report_issue_dialog.area_other_text") },
  ]);
  const MAX_TITLE = 150;
  const MAX_TEXT = 10000;

  let area = $state<IssueArea>("launcher");
  let title = $state("");
  let text = $state("");
  let attach = $state(true);
  let busy = $state(false);
  let done = $state<IssueReportResult | null>(null);

  const ready = $derived(title.trim().length > 0 && text.trim().length > 0);
  const fileName = $derived(done?.file?.split(/[\\/]/).pop() ?? null);

  // A fresh form each time it opens; what was typed is kept while it stays open.
  $effect(() => {
    if (!setup.reportOpen) {
      done = null;
      busy = false;
    }
  });

  async function submit() {
    if (!ready || busy) return;
    busy = true;
    try {
      const result = await call(commands.issueReportBuild({ area, title, description: text, attach_files: attach }));
      done = result;
      title = "";
      text = "";
      await openExternal(result.url);
      if (result.file) app.reveal("diagnostics").catch(() => {});
    } catch {
      // call() reported it.
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open={() => setup.reportOpen, (v) => !busy && (setup.reportOpen = v)}
  title={done ? t("components.report_issue_dialog.title_done") : t("components.report_issue_dialog.title_form")}
  description={done ? undefined : t("components.report_issue_dialog.intro")}
  size="lg"
  dismissible={!busy}
  explicitClose
>
  {#if done}
    <ol class="steps" data-testid="report-steps">
      <li>{t("components.report_issue_dialog.your_browser_opened_a_new")}</li>
      {#if fileName}
        <li><RichText key="components.report_issue_dialog.step_drag" args={{ file: fileName }} /></li>
      {/if}
      <li><RichText key="components.report_issue_dialog.step_create" /></li>
    </ol>
  {:else}
    <div class="form">
      <div class="about">
        <Select label={t("components.report_issue_dialog.what_is_it_about")} items={AREAS} bind:value={area} />
        <p class="qm-muted help">{AREAS.find((a) => a.value === area)?.description}</p>
      </div>
      <TextField label={t("components.report_issue_dialog.title")} placeholder={t("components.report_issue_dialog.a_short_summary_such_as")} maxlength={MAX_TITLE} bind:value={title} />
      <label class="area">
        <span class="label">{t("components.report_issue_dialog.what_happened")}</span>
        <textarea
          rows="6"
          maxlength={MAX_TEXT}
          placeholder={t("components.report_issue_dialog.what_you_did_what_you")}
          bind:value={text}
        ></textarea>
      </label>
      <Checkbox label={t("components.report_issue_dialog.make_a_report_file_to")} bind:checked={attach} />
      <p class="qm-muted help">
        {t("components.report_issue_dialog.the_file_helps_most_with")}
      </p>
    </div>
  {/if}
  {#snippet footer()}
    {#if done}
      <Button onclick={() => void openExternal(done?.url)}>{t("components.report_issue_dialog.open_page_again")}</Button>
      {#if fileName}
        <Button onclick={() => app.reveal("diagnostics").catch(() => {})}>{t("components.report_issue_dialog.open_folder")}</Button>
      {/if}
      <Button variant="primary" onclick={() => (setup.reportOpen = false)}>{t("common.done")}</Button>
    {:else}
      <Button disabled={busy} onclick={() => (setup.reportOpen = false)}>{t("common.cancel")}</Button>
      <Button variant="primary" disabled={!ready || busy} onclick={submit}>{busy ? t("common.preparing") : t("components.report_issue_dialog.open_issue_page")}</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .about {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
  }

  .area {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
  }

  .label {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  textarea::placeholder {
    color: var(--qm-text-muted);
  }

  textarea {
    width: 100%;
    padding: var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
    font-size: var(--qm-text-13);
    resize: vertical;
  }

  .help {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .steps {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    margin: 0;
    padding-left: var(--qm-space-5);
    font-size: var(--qm-text-13);
  }

</style>
