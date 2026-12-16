<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Button, Callout, Dialog, Skeleton, TextField } from "../../components/ui";
  import { call } from "../../lib/api";
  import { commands, type DiagnosticRunResult } from "../../lib/bindings";
  import {
    callerLine,
    changeLine,
    globalTraces,
    hookSummary,
    parseNames,
    resultStatus,
    suggestedText,
    traceSummary,
  } from "../../lib/diagnostics/trace";
  import { app } from "../../lib/stores/app.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { mods } from "../../lib/stores/mods.svelte";
  import { profiles } from "../../lib/stores/profiles.svelte";

  interface Props {
    open: boolean;
  }

  let { open = $bindable(false) }: Props = $props();

  let globals = $state("");
  let hooks = $state("");
  let loaded = $state(false);
  let result = $state<DiagnosticRunResult | null>(null);
  let busy = $state(false);
  let seq = 0;

  const modName = (id: string) => (mods.list.status === "ready" ? mods.list.data.find((m) => m.id === id)?.name : undefined) ?? id;
  const blocked = $derived(
    !app.startupDone
      ? t("common.after_startup")
      : game.isBusy
        ? t("diagnostics.trace_dialog.close_game")
        : (profiles.activeSummary?.is_builtin ?? false)
          ? t("diagnostics.trace_dialog.vanilla")
          : null,
  );
  const nothing = $derived(parseNames(globals).length + parseNames(hooks).length === 0);

  async function loadResult() {
    const mine = ++seq;
    try {
      const r = await call(commands.diagnosticRunResult());
      if (mine === seq) result = r;
    } catch {
      // call() showed the error.
    }
  }

  // Each time the dialog opens: the suggested names (once) and the newest result.
  $effect(() => {
    if (!open) return;
    void loadResult();
    if (loaded) return;
    call(commands.diagnosticRunPreview())
      .then((p) => {
        const s = suggestedText(p);
        if (!globals) globals = s.globals;
        if (!hooks) hooks = s.hooks;
      })
      .catch(() => {})
      .finally(() => (loaded = true));
  });

  // The result is complete once the game has closed.
  $effect(() => {
    if (open && !game.isBusy) void loadResult();
  });

  async function start() {
    if (busy || blocked || nothing) return;
    busy = true;
    try {
      await call(commands.gameLaunchDiagnostic({ globals: parseNames(globals), hooks: parseNames(hooks) }));
      await loadResult();
    } catch {
      // call() showed the error.
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open
  title={t("diagnostics.trace_dialog.title")}
  description={t("diagnostics.trace_dialog.intro")}
  initialFocus="content"
  dismissible={!busy}
>
  {#if !loaded}
    <div aria-busy="true" aria-label={t("diagnostics.trace_dialog.loading")}><Skeleton lines={2} /></div>
  {:else}
    <div class="fields">
      <TextField label={t("diagnostics.trace_dialog.globals")} bind:value={globals} placeholder="loadModSettings, saveModSettings" disabled={busy} />
      <TextField label={t("diagnostics.trace_dialog.hooks")} bind:value={hooks} placeholder="onDeath, Events.fire" disabled={busy} />
      <p class="qm-muted">
        {t("diagnostics.trace_dialog.fields_help")}
      </p>
    </div>
  {/if}
  {#if blocked}<p class="qm-muted" role="note">{blocked}</p>{/if}

  {#if result}
    {@const r = result}
    <section class="result" aria-label={t("diagnostics.trace_dialog.last_run_label")} data-testid="trace-result">
      <h4>{t("diagnostics.trace_dialog.last_run")}</h4>
      <p class="qm-muted">{resultStatus(r)}</p>
      {#if r.reported || r.globals_trace.length > 0}
        {#each globalTraces(r) as tr (tr.name)}
          <div class="item" data-testid="trace-global">
            <p><span class="name">{tr.name}</span> {traceSummary(tr)}</p>
            {#if tr.changes.length > 0}
              <ol>
                {#each tr.changes as c (c.seq)}<li>{changeLine(c, modName)}</li>{/each}
              </ol>
            {/if}
            {#if tr.mods > 1}
              <Callout tone="warn" title={t("diagnostics.trace_dialog.many_mods")}>
                {t("diagnostics.trace_dialog.many_mods_text")}
              </Callout>
            {/if}
          </div>
        {/each}
        {#each r.hook_calls as h (h.name)}
          <div class="item" data-testid="trace-hook">
            <p><span class="name">{h.name}</span> {hookSummary(h)}</p>
            {#if (h.callers ?? []).length > 0}
              <ul>
                {#each h.callers ?? [] as c (c.source + ":" + c.line)}<li>{callerLine(c, modName)}</li>{/each}
              </ul>
            {/if}
          </div>
        {/each}
      {/if}
    </section>
  {/if}

  {#snippet footer()}
    <Button disabled={busy} onclick={() => (open = false)}>{t("common.close")}</Button>
    <Button variant="primary" disabled={busy || blocked !== null || nothing || !loaded} aria-busy={busy} onclick={start}>
      {t("diagnostics.trace_dialog.start")}
    </Button>
  {/snippet}
</Dialog>

<style>
  p,
  h4 {
    margin: 0;
  }

  p,
  li {
    font-size: var(--qm-text-12);
  }

  h4 {
    font-size: var(--qm-text-13);
    font-weight: 600;
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .result {
    margin-top: var(--qm-space-3);
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding-top: var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
  }

  .item {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
  }

  .name {
    font-family: var(--qm-font-mono);
    font-weight: 600;
  }

  ol,
  ul {
    margin: 0;
    padding-left: var(--qm-space-5);
  }
</style>
