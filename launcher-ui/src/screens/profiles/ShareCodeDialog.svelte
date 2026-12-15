<script lang="ts">
  import { untrack } from "svelte";
  import { call } from "../../lib/api";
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
    if (mode !== "import") return;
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
          if (mine === seq) error = e instanceof Error ? e.message : String(e);
        });
    }, 250);
    return () => clearTimeout(timer);
  });

  async function copy() {
    try {
      await navigator.clipboard.writeText(code);
      toasts.info("Share code copied.");
    } catch {
      toasts.error("Could not copy the share code.", "Select the code and copy it manually.");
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
      await jobs.track(id, { label: `Importing ${label}`, success: () => `Imported ${label}. Switch to it from the profile menu.` });
    } catch {
      // call() or jobs.track already reported it.
    } finally {
      busy = false;
    }
  }
</script>

{#if mode === "export"}
  <Dialog bind:open title="Share code" description="Send this code to another player to share the profile.">
    <TextField label="Share code" value={code} readonly />
    {#if leftOut.length > 0}
      <p class="note" role="note">
        Not in Browse, so a code can't bring {leftOut.length === 1 ? "it" : "them"}: {leftOut.join(", ")}. Export a modpack to share
        {leftOut.length === 1 ? "it" : "them"} too.
      </p>
    {/if}
    {#snippet footer()}
      <Button variant="ghost" onclick={() => (open = false)}>Close</Button>
      <Button variant="primary" onclick={copy}>Copy share code</Button>
    {/snippet}
  </Dialog>
{:else}
  <Dialog
    bind:open
    title="Import share code"
    description="Create a new profile from a share code. Mods you don't have are downloaded from Browse. It stays inactive until you switch to it."
    size="lg"
    dismissible={!busy}
  >
    <form id="import-form" class="form" onsubmit={submit}>
      <TextField label="Share code" bind:value={input} placeholder="QM2-..." />
      {#if error}
        <p role="alert" class="note">{error}</p>
      {:else if preview}
        <PackImport {preview} bind:name bind:slot listLabel="Mods in this profile" />
      {/if}
    </form>
    {#snippet footer()}
      <Button variant="ghost" disabled={busy} onclick={() => (open = false)}>Cancel</Button>
      <Button
        variant="primary"
        type="submit"
        form="import-form"
        disabled={!preview || !name.trim() || busy || blocked !== null || !app.startupDone}
        title={blocked ?? undefined}
      >
        Import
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
