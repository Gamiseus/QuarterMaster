<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { call, errorText } from "../../lib/api";
  import { commands, type ModpackPreview } from "../../lib/bindings";
  import { Button, Dialog, TextField } from "../../components/ui";
  import { app } from "../../lib/stores/app.svelte";
  import { installs } from "../../lib/stores/installs.svelte";
  import { jobs } from "../../lib/stores/jobs.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import PackImport, { NEW_SLOT } from "./PackImport.svelte";

  interface Props {
    open?: boolean;
    mode: "import" | "export";
    /** Export mode: the code to show. Import mode: the code to start with (from a link). */
    code?: string;
    /** Export mode: the mods the code cannot bring (not in Browse). */
    leftOut?: string[];
  }

  let { open = $bindable(false), mode, code = "", leftOut = [] }: Props = $props();

  let input = $state("");
  let preview = $state<ModpackPreview | null>(null);
  let error = $state<string | null>(null);
  let name = $state("");
  let slot = $state(NEW_SLOT);
  let busy = $state(false);
  let seq = 0;

  const blocked = $derived(installs.blockReason());

  // Also when a link brings another code while the dialog is open.
  $effect(() => {
    if (open) {
      const start = mode === "import" ? code : "";
      untrack(() => {
        input = start;
        preview = null;
        error = null;
        name = "";
        slot = NEW_SLOT;
      });
    }
  });

  // Read the code once typing stops; shown in the dialog, not as a toast.
  $effect(() => {
    if (mode !== "import" || !open) return;
    const text = input.trim();
    const mine = ++seq;
    preview = null;
    error = null;
    if (!text) return;
    const timer = setTimeout(() => {
      call(commands.profileCodeInspect(text), { expect: ["invalid_input"] })
        .then((r) => {
          if (mine !== seq) return;
          preview = r;
          name = r.name;
        })
        .catch((e) => {
          if (mine === seq) error = errorText(e);
        });
    }, 250);
    return () => clearTimeout(timer);
  });

  async function copy() {
    try {
      await navigator.clipboard.writeText(code);
      toasts.info(t("common.share_code_copied"));
    } catch {
      toasts.error(t("profiles.share_code_dialog.copy_failed"), t("profiles.share_code_dialog.copy_failed_text"));
    }
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!preview || !name.trim() || busy || blocked !== null || !app.startupDone) return;
    busy = true;
    const label = name.trim();
    try {
      const id = await call(commands.profileImportCode(input.trim(), label, slot === NEW_SLOT ? null : slot));
      open = false;
      await jobs.track(id, { label: t("profiles.modpack_dialog.importing", { name: label }), success: () => t("profiles.share_code_dialog.imported", { name: label }) });
    } catch {
      // call() or jobs.track already reported it.
    } finally {
      busy = false;
    }
  }
</script>

{#if mode === "export"}
  <Dialog bind:open title={t("profiles.share_code_dialog.share_code")} description={t("profiles.share_code_dialog.send_this_code_to_another")}>
    <TextField label={t("profiles.share_code_dialog.share_code")} value={code} readonly />
    {#if leftOut.length > 0}
      <p class="note" role="note">
        {t("profiles.share_code_dialog.left_out", { count: leftOut.length, mods: leftOut.join(", ") })}
      </p>
    {/if}
    {#snippet footer()}
      <Button variant="ghost" onclick={() => (open = false)}>{t("common.close")}</Button>
      <Button variant="primary" onclick={copy}>{t("profiles.share_code_dialog.copy_share_code")}</Button>
    {/snippet}
  </Dialog>
{:else}
  <Dialog
    bind:open
    title={t("profiles.share_code_dialog.import_share_code")}
    description={t("profiles.share_code_dialog.create_a_new_profile_from")}
    size="lg"
    dismissible={!busy}
  >
    <form id="import-form" class="form" onsubmit={submit}>
      <TextField label={t("profiles.share_code_dialog.share_code")} bind:value={input} placeholder="QM2-..." />
      {#if error}
        <p role="alert" class="note">{error}</p>
      {:else if preview}
        <PackImport {preview} bind:name bind:slot listLabel={t("profiles.share_code_dialog.list")} />
      {/if}
    </form>
    {#snippet footer()}
      <Button variant="ghost" disabled={busy} onclick={() => (open = false)}>{t("common.cancel")}</Button>
      <Button
        variant="primary"
        type="submit"
        form="import-form"
        disabled={!preview || !name.trim() || busy || blocked !== null || !app.startupDone}
        title={blocked ?? undefined}
      >
        {t("profiles.share_code_dialog.import")}
      </Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .note {
    margin: var(--qm-space-3) 0 0;
    font-size: var(--qm-text-13);
    color: var(--qm-text-muted);
  }
</style>
