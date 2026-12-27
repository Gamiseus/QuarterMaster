<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { Badge, Button, EmptyState, ScrollRegion, Skeleton, Heading } from "../../components/ui";
  import type { CrashReport } from "../../lib/bindings";
  import { runtimeContentNote, canDisableSuspect, confidenceText, crashKindText, confidenceTone, crashHint, frameOwner, unownedNote, valueText } from "../../lib/diagnostics/crash";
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
  const profileName = $derived(profiles.active?.name ?? t("diagnostics.crash_list.the_active_profile"));
  const canChange = $derived(app.startupDone && !game.isBusy);

  /** An adjusted copy is the profile's fix, not its base mod's: the offer pauses the fix (D58). */
  const copyName = (c: CrashReport) => qm(c.suspected_patch_name) ?? c.suspected_patch_id ?? t("diagnostics.crash_list.the_adjusted_copy");

  async function disable(c: CrashReport) {
    pending = c.id;
    const label = t("diagnostics.crash_list.mod_in_profile", { mod: modName(c.suspected_mod_id ?? ""), profile: profileName });
    try {
      await diagnostics.disableSuspect(c.id);
      toasts.info(c.suspected_adjusted_copy ? t("diagnostics.crash_list.paused", { name: copyName(c) }) : t("diagnostics.crash_list.disabled_mod", { name: label }));
    } catch {
      // call() already showed the banner or toast.
    } finally {
      pending = null;
    }
  }

  const where = (c: CrashReport) =>
    c.crashing_file ? `${c.crashing_file}${c.crashing_line !== null ? `:${c.crashing_line}` : ""}` : null;
</script>

<section class="crashes" aria-label={t("diagnostics.crash_list.crashes")}>
  <header class="qm-band"><Heading level={2}>{t("diagnostics.crash_list.crashes")}</Heading></header>
  {#if diagnostics.crashes === null}
    <div class="pad" aria-busy="true" aria-label={t("diagnostics.crash_list.loading_crashes")}><Skeleton lines={4} /></div>
  {:else if diagnostics.crashes.length === 0}
    <EmptyState title={t("diagnostics.crash_list.no_crashes_recorded")} body={t("diagnostics.crash_list.empty_text")} />
  {:else}
    <ScrollRegion class="card-scroll edge" label={t("diagnostics.crash_list.crashes")}>
      <ul class="list" aria-label={t("diagnostics.crash_list.crash_reports")}>
        {#each diagnostics.crashes as c, n (c.id)}
          {@const suspect = c.suspected_mod_id}
          <li>
            <!-- The latest is open; the older ones open with a click. -->
            <details class="crash" open={n === 0}>
              <summary>
                <span class="message">{c.error_message}</span>
                <span class="qm-muted when">{formatTimestamp(c.timestamp)}, {crashKindText(c.crash_kind)}</span>
              </summary>
              <div class="inside">
              {#if where(c)}<p class="qm-muted where">{where(c)}</p>{/if}
              {#if c.hint}<p class="hint">{crashHint(c.hint_id, c.hint)}</p>{/if}
              {#if (c.findings ?? []).length > 0}
                <ul class="findings" aria-label={t("diagnostics.crash_list.what_the_crash_points_at")}>
                  {#each c.findings ?? [] as f, i (i)}
                    <li><Badge tone={confidenceTone(f)} icon={false}>{confidenceText(f)}</Badge> <span>{qm(f.text)}</span></li>
                  {/each}
                </ul>
              {:else if unownedNote(c)}
                <p class="qm-muted note">{unownedNote(c)}</p>
                {#if (c.runtime_content ?? []).length > 0}
                  <p class="note">{runtimeContentNote()}</p>
                  <ul class="mono" aria-label={t("diagnostics.crash_list.what_mods_gave_the_game")}>
                    {#each c.runtime_content ?? [] as line, i (i)}<li>{line}</li>{/each}
                  </ul>
                {/if}
              {/if}
              {#if (c.values ?? []).length > 0 || (c.frames ?? []).length > 0 || (c.recent_log ?? []).length > 0 || ((c.findings ?? []).length > 0 && (c.runtime_content ?? []).length > 0) || c.traceback}
                <details class="more">
                  <summary>{t("common.details")}</summary>
                  {#if (c.values ?? []).length > 0}
                    <p class="label">{t("diagnostics.crash_list.values_where_it_failed")}</p>
                    <ul class="mono" aria-label={t("diagnostics.crash_list.values_where_it_failed")}>
                      {#each c.values ?? [] as v, i (i)}
                        <li>{v.expr} = {valueText(v)}{#if (v.from ?? []).length > 0}<span class="qm-muted">{" " + t("diagnostics.crash_list.value_from", { from: (v.from ?? []).join("; ") })}</span>{/if}</li>
                      {/each}
                    </ul>
                  {/if}
                  {#if (c.frames ?? []).length > 0}
                    <p class="label">{t("diagnostics.crash_list.call_stack_from_where_it")}</p>
                    <ol class="mono" aria-label={t("diagnostics.crash_list.call_stack")}>
                      {#each c.frames ?? [] as fr, i (i)}
                        <li>{fr.function ? t("diagnostics.crash_list.frame_in", { frame: fr.label, fn: fr.function }) : fr.label} <span class="qm-muted">({frameOwner(fr, modName)})</span></li>
                      {/each}
                    </ol>
                  {/if}
                  {#if (c.findings ?? []).length > 0 && (c.runtime_content ?? []).length > 0}
                    <p class="label">{t("diagnostics.crash_list.what_mods_gave_the_game")}</p>
                    <ul class="mono" aria-label={t("diagnostics.crash_list.what_mods_gave_the_game")}>
                      {#each c.runtime_content ?? [] as line, i (i)}<li>{line}</li>{/each}
                    </ul>
                  {/if}
                  {#if (c.recent_log ?? []).length > 0}
                    <p class="label">{t("diagnostics.crash_list.the_log_just_before")}</p>
                    <pre class="mono">{(c.recent_log ?? []).join("\n")}</pre>
                  {/if}
                  {#if c.traceback}
                    <p class="label">{t("diagnostics.crash_list.traceback")}</p>
                    <pre class="mono">{c.traceback}</pre>
                  {/if}
                </details>
              {/if}
              {#if suspect}
                <div class="suspect">
                  <span>
                    {c.suspected_patch_name ? t("diagnostics.crash_list.suspected_patch", { mod: modName(suspect), patch: qm(c.suspected_patch_name) }) : t("diagnostics.crash_list.suspected", { mod: modName(suspect) })}
                  </span>
                  {#if c.suspected_adjusted_copy}
                    <Button size="sm" disabled={!canChange || pending !== null} onclick={() => disable(c)}>
                      {t("diagnostics.crash_list.pause", { name: copyName(c) })}
                    </Button>
                  {:else if enabled.has(suspect) && canDisableSuspect(c)}
                    <Button size="sm" disabled={!canChange || pending !== null} onclick={() => disable(c)}>
                      {t("diagnostics.crash_list.disable", { mod: modName(suspect), profile: profileName })}
                    </Button>
                  {:else if !enabled.has(suspect)}
                    <Badge tone="neutral">{t("diagnostics.crash_list.disabled")}</Badge>
                  {/if}
                </div>
              {/if}
              </div>
            </details>
          </li>
        {/each}
      </ul>
    </ScrollRegion>
  {/if}
</section>

<style>
  .crashes {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .crashes > .qm-band {
    padding-inline: var(--qm-space-4);
  }

  .crashes > :global(.card-scroll) {
    flex: 0 1 auto;
    min-height: 0;
  }

  .pad {
    padding: var(--qm-space-3) var(--qm-space-4);
  }

  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .list > li + li {
    border-top: 1px solid var(--qm-border);
  }

  .crash > summary {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0 var(--qm-space-3);
    padding: 6px var(--qm-space-4);
    list-style: none;
  }

  .crash > summary:hover .message {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .inside {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    padding: 0 var(--qm-space-4) var(--qm-space-3);
  }

  .suspect {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2) var(--qm-space-3);
    margin-top: var(--qm-space-1);
    font-size: var(--qm-text-13);
  }

  /* It names a mod: a long one wraps. */
  .suspect :global(button) {
    padding-block: 2px;
    text-align: start;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .when,
  .where {
    font-size: var(--qm-text-12);
  }

  .message {
    font-size: var(--qm-text-13);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .where {
    margin: 0;
    font-family: var(--qm-font-mono);
    overflow-wrap: anywhere;
  }

  /* How sure it is, then what it says; the words line up. */
  .findings li {
    display: grid;
    grid-template-columns: minmax(4em, max-content) minmax(0, 1fr);
    align-items: baseline;
    gap: var(--qm-space-2);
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
