<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Skeleton } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { recordState } from "../../../lib/patches/state";
  import PatchRow from "./PatchRow.svelte";
  import { commands, type FileStat, type PatchExecutionRecord } from "../../../lib/bindings";

  interface Props {
    stats: FileStat[];
    modNames: Record<string, string>;
    canMutate: boolean;
    /** Opens a file's own order, with `patchId` picked. */
    onopen: (file: string, patchId?: string) => void;
  }

  let { stats, modNames, canMutate, onopen }: Props = $props();

  // Read-only: every changed file's patches in application order. Reordering is per file.
  let byFile = $state<Record<string, PatchExecutionRecord[] | null>>({});

  $effect(() => {
    for (const s of stats) {
      call(commands.fileDiffGet(s.target_file), { expect: ["not_found"] })
        .then((r) => (byFile = { ...byFile, [s.target_file]: r.status === "ready" ? r.data.result.records : [] }))
        .catch(() => (byFile = { ...byFile, [s.target_file]: [] }));
    }
  });
</script>

<div class="all-order">
  {#each stats as s (s.target_file)}
    {@const recs = byFile[s.target_file]}
    <section aria-label={t("mods.all_order.order_in", { file: s.target_file })}>
      <h4 class="qm-band"><button type="button" class="file" onclick={() => onopen(s.target_file)}>{s.target_file}</button></h4>
      {#if recs === undefined || recs === null}
        <div class="loading"><Skeleton lines={2} /></div>
      {:else}
        <ol>
          {#each recs as r, i (r.patch_id)}
            <li>
              <PatchRow
                n={i + 1}
                id={r.patch_id}
                name={qm(r.patch_name) || r.patch_id}
                modId={r.mod_id}
                modName={modNames[r.mod_id] ?? r.mod_id}
                state={recordState(r)}
                {canMutate}
                onpick={() => onopen(s.target_file, r.patch_id)}
              >
                {#snippet note()}{#if r.group}<span>{r.group}</span>{/if}{/snippet}
              </PatchRow>
            </li>
          {/each}
        </ol>
      {/if}
    </section>
  {/each}
</div>

<style>
  h4 {
    margin: 0;
    padding-inline: var(--qm-space-4);
  }

  .file {
    padding: 0;
    border: 0;
    background: none;
    color: var(--qm-text);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    font-weight: 600;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .file:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .loading {
    padding: var(--qm-space-2) var(--qm-space-4);
  }
</style>
