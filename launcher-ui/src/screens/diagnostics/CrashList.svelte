<script lang="ts">
  import { Badge, Button, EmptyState, Inset, Panel, ScrollRegion, Skeleton, StencilHeading } from "../../components/ui";
  import type { CrashReport } from "../../lib/bindings";
  import { RUNTIME_CONTENT_NOTE, canDisableSuspect, confidenceTone, frameOwner, unownedNote, valueText } from "../../lib/diagnostics/crash";
  import { formatTimestamp } from "../../lib/saves/format";
  import { app } from "../../lib/stores/app.svelte";
  import { diagnostics } from "../../lib/stores/diagnostics.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { mods } from "../../lib/stores/mods.svelte";
  import { profiles } from "../../lib/stores/profiles.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";

  let pending = $state<string | null>(null);

  const modName = (id: string) => (mods.list.status === "ready" ? mods.list.data.find((m) => m.id === id)?.name : undefined) ?? id;
  const enabled = $derived(new Set(profiles.active?.enabled_mods ?? []));
  const profileName = $derived(profiles.active?.name ?? "the active profile");
  const canChange = $derived(app.startupDone && !game.isBusy);

  /** An adjusted copy is the profile's fix, not its base mod's: the offer pauses the fix (D58). */
  const copyName = (c: CrashReport) => c.suspected_patch_name ?? c.suspected_patch_id ?? "the adjusted copy";

  async function disable(c: CrashReport) {
    pending = c.id;
    const label = `${modName(c.suspected_mod_id ?? "")} in ${profileName}`;
    try {
      await diagnostics.disableSuspect(c.id);
      toasts.info(c.suspected_adjusted_copy ? `Paused ${copyName(c)}. Launch the game to test without it.` : `Disabled ${label}.`);
    } catch {
      // call() already showed the banner or toast.
    } finally {
      pending = null;
    }
  }

  const where = (c: CrashReport) =>
    c.crashing_file ? `${c.crashing_file}${c.crashing_line !== null ? `:${c.crashing_line}` : ""}` : null;
</script>

<Panel class="crashes">
  <StencilHeading level={2}>Crashes</StencilHeading>
  {#if diagnostics.crashes === null}
    <div aria-busy="true" aria-label="Loading crashes"><Skeleton lines={4} /></div>
  {:else if diagnostics.crashes.length === 0}
    <EmptyState title="No crashes recorded." body="Crash reports from the game show up here with the mod that likely caused them." />
  {:else}
    <ScrollRegion class="card-scroll" label="Crashes">
      <ul class="list" aria-label="Crash reports">
        {#each diagnostics.crashes as c (c.id)}
          {@const suspect = c.suspected_mod_id}
          <li>
            <Inset class="crash">
              <div class="top">
                <span class="qm-muted when">{formatTimestamp(c.timestamp)}</span>
                <Badge>{c.crash_kind.replaceAll("_", " ")}</Badge>
              </div>
              <p class="message">{c.error_message}</p>
              {#if where(c)}<p class="qm-muted where">{where(c)}</p>{/if}
              {#if c.hint}<p class="hint">{c.hint}</p>{/if}
              {#if (c.findings ?? []).length > 0}
                <ul class="findings" aria-label="What the crash points at">
                  {#each c.findings ?? [] as f, i (i)}
                    <li><Badge tone={confidenceTone(f)} icon={false}>{f.confidence}</Badge> <span>{f.text}</span></li>
                  {/each}
                </ul>
              {:else if unownedNote(c)}
                <p class="qm-muted note">{unownedNote(c)}</p>
                {#if (c.runtime_content ?? []).length > 0}
                  <p class="note">{RUNTIME_CONTENT_NOTE}</p>
                  <ul class="mono" aria-label="What mods gave the game besides patches">
                    {#each c.runtime_content ?? [] as line, i (i)}<li>{line}</li>{/each}
                  </ul>
                {/if}
              {/if}
              {#if (c.values ?? []).length > 0 || (c.frames ?? []).length > 0 || (c.recent_log ?? []).length > 0 || ((c.findings ?? []).length > 0 && (c.runtime_content ?? []).length > 0) || c.traceback}
                <details class="more">
                  <summary>Details</summary>
                  {#if (c.values ?? []).length > 0}
                    <p class="label">Values where it failed</p>
                    <ul class="mono" aria-label="Values where it failed">
                      {#each c.values ?? [] as v, i (i)}
                        <li>{v.expr} = {valueText(v)}{#if (v.from ?? []).length > 0}<span class="qm-muted">{` (in ${(v.from ?? []).join("; ")})`}</span>{/if}</li>
                      {/each}
                    </ul>
                  {/if}
                  {#if (c.frames ?? []).length > 0}
                    <p class="label">Call stack, from where it failed</p>
                    <ol class="mono" aria-label="Call stack">
                      {#each c.frames ?? [] as fr, i (i)}
                        <li>{fr.label}{#if fr.function}{` in ${fr.function}`}{/if} <span class="qm-muted">({frameOwner(fr, modName)})</span></li>
                      {/each}
                    </ol>
                  {/if}
                  {#if (c.findings ?? []).length > 0 && (c.runtime_content ?? []).length > 0}
                    <p class="label">What mods gave the game besides patches</p>
                    <ul class="mono" aria-label="What mods gave the game besides patches">
                      {#each c.runtime_content ?? [] as line, i (i)}<li>{line}</li>{/each}
                    </ul>
                  {/if}
                  {#if (c.recent_log ?? []).length > 0}
                    <p class="label">The log just before</p>
                    <pre class="mono">{(c.recent_log ?? []).join("\n")}</pre>
                  {/if}
                  {#if c.traceback}
                    <p class="label">Traceback</p>
                    <pre class="mono">{c.traceback}</pre>
                  {/if}
                </details>
              {/if}
              {#if suspect}
                <div class="suspect">
                  <span>
                    Suspected: {modName(suspect)}{c.suspected_patch_name ? `, patch ${c.suspected_patch_name}` : ""}
                  </span>
                  {#if c.suspected_adjusted_copy}
                    <Button size="sm" disabled={!canChange || pending !== null} onclick={() => disable(c)}>
                      Pause {copyName(c)}
                    </Button>
                  {:else if enabled.has(suspect) && canDisableSuspect(c)}
                    <Button size="sm" disabled={!canChange || pending !== null} onclick={() => disable(c)}>
                      Disable {modName(suspect)} in {profileName}
                    </Button>
                  {:else if !enabled.has(suspect)}
                    <Badge tone="neutral">Disabled</Badge>
                  {/if}
                </div>
              {/if}
            </Inset>
          </li>
        {/each}
      </ul>
    </ScrollRegion>
  {/if}
</Panel>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* Each report is its own inset box, so neighbouring reports never run together. */
  .list :global(.crash) {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
  }

  .top,
  .suspect {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .suspect {
    justify-content: space-between;
    font-size: var(--qm-text-13);
  }

  .when,
  .where {
    font-size: var(--qm-text-12);
  }

  .message {
    margin: 0;
    font-size: var(--qm-text-13);
    overflow-wrap: anywhere;
  }

  .where {
    margin: 0;
    font-family: var(--qm-font-mono);
  }

  .hint,
  .note {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .findings {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--qm-text-13);
    overflow-wrap: anywhere;
  }

  .mono {
    margin: 0;
    padding-left: 0;
    list-style-position: inside;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }

  pre.mono {
    padding: 0;
    white-space: pre-wrap;
  }

  .more summary {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    cursor: pointer;
  }

  .label {
    margin: var(--qm-space-2) 0 var(--qm-space-1);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }
</style>
