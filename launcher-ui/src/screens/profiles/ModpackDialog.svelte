<script lang="ts">
  import { call } from "../../lib/api";
  import { commands, type ModpackPreview } from "../../lib/bindings";
  import { Button, Dialog, Skeleton } from "../../components/ui";
  import { app } from "../../lib/stores/app.svelte";
  import { installs } from "../../lib/stores/installs.svelte";
  import { jobs } from "../../lib/stores/jobs.svelte";
  import PackImport, { NEW_SLOT } from "./PackImport.svelte";

  interface Props {
    open?: boolean;
    /** The `.qmpack` to preview (picked in a file dialog or dropped). */
    path: string | null;
  }

  let { open = $bindable(false), path }: Props = $props();

  let preview = $state<ModpackPreview | null>(null);
  let error = $state<string | null>(null);
  let name = $state("");
  let slot = $state(NEW_SLOT);
  let busy = $state(false);
  let seq = 0;

  const blocked = $derived(installs.blockReason());

  $effect(() => {
    if (!open || !path) return;
    const p = path;
    const mine = ++seq;
    preview = null;
    error = null;
    slot = NEW_SLOT;
    // Shown in the dialog, not as a toast.
    call(commands.modpackInspect(p), { expect: ["invalid_input", "not_found", "io"] })
      .then((r) => {
        if (mine !== seq) return;
        preview = r;
        name = r.name;
      })
      .catch((e) => {
        if (mine === seq) error = e instanceof Error ? e.message : String(e);
      });
  });

  async function importPack() {
    if (!path || !preview || busy) return;
    busy = true;
    const label = name.trim();
    try {
      const id = await call(commands.modpackImport(path, label, slot === NEW_SLOT ? null : slot));
      open = false;
      await jobs.track(id, { label: `Importing ${label}`, success: () => `Imported the modpack "${label}".` });
    } catch {
      // call() or jobs.track already reported it.
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title="Import modpack" size="lg" dismissible={!busy}>
  {#if error}
    <p role="alert" class="error">{error}</p>
  {:else if !preview}
    <div aria-busy="true" aria-label="Reading the modpack"><Skeleton lines={5} /></div>
  {:else}
    <PackImport {preview} bind:name bind:slot listLabel="Mods in this modpack" />
  {/if}
  {#snippet footer()}
    <Button variant="ghost" disabled={busy} onclick={() => (open = false)}>Cancel</Button>
    <Button
      variant="primary"
      disabled={!preview || !name.trim() || busy || blocked !== null || !app.startupDone}
      title={blocked ?? undefined}
      onclick={importPack}
    >
      Import
    </Button>
  {/snippet}
</Dialog>

<style>
  .error {
    margin: var(--qm-space-3) 0 0;
    font-size: var(--qm-text-13);
  }
</style>
