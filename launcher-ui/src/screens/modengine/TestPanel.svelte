<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Badge, Button, Callout, Switch } from "../../components/ui";
  import { call } from "../../lib/api";
  import { commands } from "../../lib/bindings";
  import { app } from "../../lib/stores/app.svelte";
  import { loadOrder } from "../../lib/stores/loadorder.svelte";
  import { isProblemLine, linkOf } from "../../lib/engine/testlog";
  import { engine } from "../../lib/stores/engine.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { logs } from "../../lib/stores/logs.svelte";
  import { saves } from "../../lib/stores/saves.svelte";
  import { studio } from "../../lib/stores/studio.svelte";

  interface Props {
    onclose: () => void;
  }

  let { onclose }: Props = $props();

  let all = $state(false);

  $effect(() => {
    logs.ensureLoaded("runtime");
    logs.ensureLoaded("runtime_errors");
  });

  const files = $derived(engine.tree.filter((e) => !e.folder).map((e) => e.path));
  /** Module patches load the mod's file under their own name; the log uses that name. */
  const modules = $derived(
    new Map(
      (studio.patches?.patches ?? [])
        .filter((p) => p.draft.kind === "module" && p.draft.name && p.draft.source[0])
        .map((p) => [p.draft.name, p.draft.source[0]] as [string, string]),
    ),
  );
  const lines = $derived.by(() => {
    const merged = [...logs.lines.runtime_errors, ...logs.lines.runtime].sort((a, b) => a.seq - b.seq);
    const shown = all ? merged : merged.filter((l) => isProblemLine(l.line));
    return shown.slice(-300).map((l) => ({ ...l, link: linkOf(l.line, files, modules) }));
  });

  const stage = $derived(game.status.stage.stage);
  const STAGE: Record<string, { tone: "ok" | "warn" | "danger" | "info"; text: string }> = $derived({
    idle: { tone: "ok", text: t("modengine.test_panel.idle") },
    deploying: { tone: "info", text: t("modengine.test_panel.deploying") },
    running: { tone: "info", text: t("modengine.test_panel.running") },
    restoring: { tone: "info", text: t("modengine.test_panel.restoring") },
    failed: { tone: "danger", text: t("modengine.test_panel.failed") },
  });

  const plan = $derived(engine.testPlan);
  const summary = $derived.by(() => {
    if (!plan) return "";
    const req = plan.requires.length;
    const off = plan.turned_off.length;
    const others = t("modengine.test_panel.others_off", { count: off });
    return req
      ? t("modengine.test_panel.runs_with", { name: plan.mod_name, count: req, others })
      : t("modengine.test_panel.runs", { name: plan.mod_name, others });
  });

  /** The save backup taken before the last test, while it can be put back. */
  let backup = $state<{ slot: string; id: string } | null>(null);
  let restoreAsked = $state(false);
  let restoring = $state(false);
  let restored = $state(false);

  // When the test ends, the save backup it made.
  $effect(() => {
    const id = engine.testRun;
    backup = null;
    if (id && stage === "idle") untrack(() => void findBackup(id));
  });

  // The names of the mod's modules, for the links of their log lines.
  $effect(() => {
    const folder = engine.folder;
    if (folder && studio.folder !== folder) untrack(() => void studio.load(folder).catch(() => {}));
  });

  /** Only while the test is the profile's last run: a later one's progress is not the test's. */
  async function findBackup(id: string) {
    const profileId = app.settings?.active_profile_id;
    if (!profileId) return;
    const last = (await call(commands.runsList(profileId)).catch(() => []))[0];
    if (last?.run_id !== id || engine.testRun !== id || game.isBusy) return;
    const { save_slot_id: slot, save_backup_id: made } = last.trial ?? {};
    backup = slot && made ? { slot, id: made } : null;
    restored = false;
    restoreAsked = false;
  }

  async function putBack() {
    if (!backup) return;
    restoring = true;
    try {
      await saves.restore(backup.slot, backup.id);
      restored = true;
      restoreAsked = false;
    } catch {
      // call() reported it.
    } finally {
      restoring = false;
    }
  }

  async function turnOn(id: string) {
    await loadOrder.whileChanging(() => call(commands.modSetEnabled(id, true))).catch(() => {});
    await engine.loadTestPlan().catch(() => {});
  }

  async function sync() {
    await app.syncWorkspace().catch(() => {});
    await engine.load().catch(() => {});
    await engine.loadTestPlan().catch(() => {});
  }

  async function open(path: string, line: number) {
    engine.view = "files";
    await engine.open(path).catch(() => {});
    engine.jumpTo(path, line);
  }
</script>

<section class="test" aria-label={t("modengine.test_panel.test_run")}>
  <header class="head">
    <h2 class="qm-stencil title">{t("modengine.test_panel.test_run")}</h2>
    <Badge tone={STAGE[stage]?.tone ?? "info"}>{STAGE[stage]?.text ?? stage}</Badge>
    <span class="spacer"></span>
    <Switch label={t("modengine.test_panel.show_every_log_line")} checked={all} onCheckedChange={(v: boolean) => (all = v)} />
    <Button size="sm" variant="ghost" onclick={onclose}>{t("common.hide")}</Button>
  </header>
  {#if plan?.blocked}
    <Callout tone="warn" title={t("modengine.test_panel.this_test_cannot_run_yet")}>
      {qm(plan.message)}
      {#snippet action()}
        {#if plan.blocked === "off"}
          <Button size="sm" onclick={() => turnOn(plan.mod_id)}>{t("modengine.test_panel.turn_it_on")}</Button>
        {:else if plan.blocked === "required_off"}
          {@const off = plan.requires.find((r) => !r.enabled)}
          {#if off}<Button size="sm" onclick={() => turnOn(off.id)}>{t("modengine.test_panel.turn_on", { name: off.name })}</Button>{/if}
        {:else if plan.blocked === "not_in_set"}
          <Button size="sm" onclick={sync}>{t("modengine.test_panel.sync_now")}</Button>
        {/if}
      {/snippet}
    </Callout>
  {:else if plan}
    <p class="qm-muted summary">
      {summary}
      {app.settings?.debug_mode ? t("modengine.test_panel.debug_on") : t("modengine.test_panel.debug_off")}
      {#if !app.settings?.debug_mode}<button type="button" class="link" onclick={() => app.goTo("launcher", "settings")}>{t("common.settings")}</button>{/if}
    </p>
  {/if}
  {#if backup && stage === "idle"}
    <div class="restore">
      {#if restored}
        <span class="qm-muted">{t("modengine.test_panel.the_save_is_back_to")}</span>
      {:else if restoreAsked}
        <span>{t("modengine.test_panel.the_save_goes_back_to")}</span>
        <Button size="sm" variant="danger" disabled={restoring} onclick={putBack}>{t("modengine.test_panel.put_the_save_back")}</Button>
        <Button size="sm" variant="ghost" disabled={restoring} onclick={() => (restoreAsked = false)}>{t("modengine.test_panel.keep_it")}</Button>
      {:else}
        <span class="qm-muted">{t("modengine.test_panel.the_save_was_backed_up")}</span>
        <Button size="sm" variant="ghost" onclick={() => (restoreAsked = true)}>{t("modengine.test_panel.put_the_save_back")}</Button>
      {/if}
    </div>
  {/if}
  {#if lines.length === 0}
    <p class="qm-muted empty">{all ? t("modengine.test_panel.nothing_yet") : t("modengine.test_panel.no_errors")}</p>
  {:else}
    <ol class="log" aria-label={t("modengine.test_panel.log_lines")}>
      {#each lines as l (l.seq)}
        <li class={["line", { problem: isProblemLine(l.line) }]}>
          {#if l.link}
            {l.line.slice(0, l.link.start)}<button type="button" class="link" onclick={() => l.link && open(l.link.path, l.link.line)}
              >{l.line.slice(l.link.start, l.link.end)}</button
            >{l.line.slice(l.link.end)}
          {:else}
            {l.line}
          {/if}
        </li>
      {/each}
    </ol>
  {/if}
</section>

<style>
  .test {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    gap: var(--qm-space-1);
    min-height: 0;
    padding-top: var(--qm-space-2);
    border-top: 1px solid var(--qm-border);
  }

  .head {
    display: flex;
    align-items: center;
    gap: var(--qm-space-3);
  }

  .title {
    margin: 0;
    font-size: var(--qm-text-13);
    color: var(--qm-text-muted);
  }

  .spacer {
    flex: 1;
  }

  .restore {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
    font-size: var(--qm-text-12);
  }

  .summary {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .empty {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .log {
    position: relative;
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .line {
    padding: 1px var(--qm-space-2);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .line.problem {
    color: var(--qm-warn);
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--qm-accent-text);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
</style>
