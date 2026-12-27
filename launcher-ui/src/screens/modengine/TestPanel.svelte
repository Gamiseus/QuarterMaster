<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Badge, Button, Callout, Checkbox, Select, Switch } from "../../components/ui";
  import { call } from "../../lib/api";
  import { commands, type LiveStart } from "../../lib/bindings";
  import { app } from "../../lib/stores/app.svelte";
  import { loadOrder } from "../../lib/stores/loadorder.svelte";
  import { showLauncher } from "../../lib/engine/windows";
  import { isProblemLine, linkOf } from "../../lib/engine/testlog";
  import { engine } from "../../lib/stores/engine.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { layout } from "../../lib/stores/layout.svelte";
  import { live } from "../../lib/stores/live.svelte";
  import { logs } from "../../lib/stores/logs.svelte";
  import { saves } from "../../lib/stores/saves.svelte";
  import { studio } from "../../lib/stores/studio.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import LiveConsole from "./LiveConsole.svelte";

  let all = $state(false);
  let find = $state("");

  const STARTS = $derived([
    { value: "menu", label: t("modengine.live.menu") },
    { value: "classic", label: t("modengine.live.classic") },
    { value: "campaign", label: t("modengine.live.campaign") },
    { value: "trench", label: t("modengine.live.trench") },
  ]);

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
    const q = find.trim().toLowerCase();
    // A text looked for is looked for in every line.
    const shown = q ? merged.filter((l) => l.line.toLowerCase().includes(q)) : all ? merged : merged.filter((l) => isProblemLine(l.line));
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

  let readying = $state(false);

  /** All that stands in the test's way and can be helped: the launcher's copy, then what is turned off. */
  async function makeReady() {
    readying = true;
    try {
      if (engine.testPlan?.blocked === "not_in_set") {
        await app.syncWorkspace();
        await engine.load();
        await engine.loadTestPlan();
      }
      const p = engine.testPlan;
      if (p?.blocked === "off") {
        const off = [...(p.enabled ? [] : [p.mod_id]), ...p.requires.filter((r) => !r.enabled).map((r) => r.id)];
        await loadOrder.whileChanging(() => call(commands.modsSetEnabled(off, true)));
        await engine.loadTestPlan();
      }
    } catch {
      // call() reported it.
    } finally {
      readying = false;
    }
  }

  async function open(path: string, line: number) {
    await engine.open(path).catch(() => {});
    engine.jumpTo(path, line);
  }
</script>

<section class="test" aria-label={t("modengine.test_panel.test_run")}>
  <header class="head">
    <Badge tone={STAGE[stage]?.tone ?? "info"}>{STAGE[stage]?.text ?? stage}</Badge>
    <div class="begin">
      <span>{t("modengine.live.start_in")}</span>
      <Select label={t("modengine.live.start_in")} hideLabel items={STARTS} bind:value={() => layout.testStart ?? "menu", (v) => (layout.testStart = v === "menu" ? null : (v as LiveStart))} />
      <Checkbox label={t("modengine.live.own_career")} title={t("modengine.live.own_career_title")} bind:checked={layout.testCareer} />
      <Checkbox label={t("modengine.live.send_saved")} title={t("modengine.live.send_title")} bind:checked={layout.testSend} />
    </div>
    <span class="spacer"></span>
    <input class="qm-field" type="search" placeholder={t("modengine.live.log_find")} aria-label={t("modengine.live.log_find")} bind:value={find} />
    <Button size="sm" variant="ghost" disabled={lines.length === 0} onclick={() => void navigator.clipboard.writeText(lines.map((l) => l.line).join("\n")).then(() => toasts.info(t("modengine.live.log_copied", { count: lines.length })))}>{t("modengine.live.log_copy")}</Button>
    <Switch label={t("modengine.test_panel.show_every_log_line")} checked={all} onCheckedChange={(v: boolean) => (all = v)} />
  </header>
  {#if plan?.blocked}
    <Callout tone="warn" title={t("modengine.test_panel.this_test_cannot_run_yet")}>
      {qm(plan.message)}
      {#snippet action()}
        {#if plan.blocked === "off" || plan.blocked === "not_in_set"}
          <Button size="sm" disabled={readying} onclick={makeReady}>{t("modengine.test_panel.make_ready")}</Button>
        {/if}
      {/snippet}
    </Callout>
  {:else if plan}
    <p class="qm-muted summary">
      {summary}
      {app.settings?.debug_mode ? t("modengine.test_panel.debug_on") : t("modengine.test_panel.debug_off")}
      {#if !app.settings?.debug_mode}<button type="button" class="link" onclick={() => showLauncher("settings")}>{t("common.settings")}</button>{/if}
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
  {#if engine.folder}
    {@const folder = engine.folder}
    <details class="first">
      <summary>{t("modengine.live.first")}{#if layout.testFirst[folder]}<code>{layout.testFirst[folder]}</code>{/if}</summary>
      <textarea class="qm-field" rows="3" spellcheck="false" aria-label={t("modengine.live.first")} placeholder={t("modengine.live.first_hint")} value={layout.testFirst[folder] ?? ""} onchange={(e) => (layout.testFirst = { ...layout.testFirst, [folder]: e.currentTarget.value })}></textarea>
    </details>
  {/if}
  <div class="both">
  {#if live.ready || live.lines.length > 0}<LiveConsole />{/if}
  <div class="logs">
  {#if lines.length === 0}
    <p class="qm-muted empty">{find.trim() ? t("modengine.outline.nothing_found") : all ? t("modengine.test_panel.nothing_yet") : t("modengine.test_panel.no_errors")}</p>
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
  </div>
  </div>
</section>

<style>
  .test {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    gap: var(--qm-space-1);
    min-height: 0;
    padding: var(--qm-space-2) var(--qm-space-3);
    overflow: auto;
  }

  .head input[type="search"] {
    flex: 0 1 14em;
    width: auto;
    min-width: 8em;
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-3);
  }

  .spacer {
    flex: 1;
  }

  .begin {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-3);
  }

  .first {
    font-size: var(--qm-text-12);
  }

  .first summary {
    overflow: hidden;
    cursor: pointer;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .first code {
    margin-left: var(--qm-space-2);
    color: var(--qm-text-muted);
  }

  .first textarea {
    width: 100%;
    margin-top: var(--qm-space-1);
    font-family: var(--qm-font-mono);
  }

  .both {
    display: grid;
    flex: 1;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 24em), 1fr));
    gap: var(--qm-space-2);
    min-height: 0;
    overflow: auto;
  }

  .logs {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 4em;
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
    flex: 1;
    min-height: 0;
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
