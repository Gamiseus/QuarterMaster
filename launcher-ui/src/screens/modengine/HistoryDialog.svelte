<script lang="ts">
  // What a file was before QM Engine wrote it, whole or against what it is now, and putting one of them back.
  import { t } from "../../lib/i18n.svelte";
  import { Button, Dialog, Tabs } from "../../components/ui";
  import { call } from "../../lib/api";
  import { commands, type EngineVersion } from "../../lib/bindings";
  import { changesOf } from "../../lib/engine/changes";
  import { engine } from "../../lib/stores/engine.svelte";
  import ChangeLines from "./ChangeLines.svelte";

  const path = $derived(engine.history);
  let versions = $state.raw<EngineVersion[] | null>(null);
  let picked = $state<string | null>(null);
  let was = $state<string | null>(null);
  let now = $state("");
  let view = $state("file");
  const tabs = $derived([
    { value: "file", label: t("modengine.history.file") },
    { value: "since", label: t("modengine.history.since") },
  ]);

  $effect(() => {
    const folder = engine.folder;
    const file = path;
    versions = null;
    picked = null;
    was = null;
    if (!folder || !file) return;
    void engine.peek(file).then((text) => (now = text ?? "")).catch(() => {});
    call(commands.engineVersions(folder, file))
      .then((all) => {
        if (engine.history !== file) return;
        versions = all;
        if (all[0]) show(all[0].id);
      })
      .catch(() => (engine.history = null));
  });

  function show(id: string) {
    const folder = engine.folder;
    if (!folder || !path) return;
    picked = id;
    call(commands.engineVersion(folder, path, id))
      .then((text) => {
        if (picked === id) was = text;
      })
      .catch(() => {});
  }

  const changes = $derived(was === null ? [] : changesOf(was, now));

  async function putBack() {
    if (!path || was === null) return;
    const file = path;
    await engine.put([{ path: file, text: was }]);
    engine.history = null;
    await engine.open(file);
  }

  const day = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
</script>

<Dialog bind:open={() => path !== null, (v) => !v && (engine.history = null)} title={t("modengine.history.title", { path: path ?? "" })} size="xl">
  {#if versions?.length === 0}
    <p class="qm-muted">{t("modengine.history.none")}</p>
  {:else}
    <div class="both">
      <ul aria-label={t("modengine.history.versions")}>
        {#each versions ?? [] as v (v.id)}
          <li><button type="button" aria-current={picked === v.id ? "true" : undefined} onclick={() => show(v.id)}><span>{day.format(new Date(v.until * 1000))}</span><span class="qm-muted">{t("modengine.history.lines", { count: v.lines })}</span></button></li>
        {/each}
      </ul>
      <Tabs bind:value={view} {tabs} fill>
        {#snippet content(tab)}
          {#if was === null}
            <!-- being read -->
          {:else if tab === "file"}
            <pre class="text">{was}</pre>
          {:else if changes.length === 0}
            <p class="qm-muted">{t("modengine.history.same")}</p>
          {:else}
            <p class="signs"><span class="was">- {t("modengine.history.was")}</span><span class="now">+ {t("modengine.history.now")}</span></p>
            {#each changes as c (`${picked}:${c.line}:${c.was.length}:${c.now.length}`)}
              <div class="change"><span class="line">{c.line}</span><ChangeLines change={c} opens /></div>
            {/each}
          {/if}
        {/snippet}
      </Tabs>
    </div>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (engine.history = null)}>{t("common.close")}</Button>
    <Button disabled={changes.length === 0} onclick={() => void putBack().catch(() => {})}>{t("modengine.history.put_back")}</Button>
  {/snippet}
</Dialog>

<style>
  .both {
    display: grid;
    grid-template-columns: minmax(11em, 16em) minmax(0, 1fr);
    gap: var(--qm-space-3);
    height: 100%;
    min-height: 0;
    font-size: var(--qm-text-12);
  }

  ul {
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow: auto;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    list-style: none;
  }

  ul button {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0 var(--qm-space-2);
    width: 100%;
    min-height: var(--qm-row-h);
    align-items: center;
    padding: var(--qm-space-1) var(--qm-space-2);
    border: 0;
    background: none;
    color: var(--qm-text);
    font: inherit;
    text-align: left;
  }

  ul button:hover {
    background: var(--qm-hover);
  }

  ul button[aria-current] {
    background: var(--qm-raised);
  }

  ul button:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  p {
    margin: 0;
    padding: var(--qm-space-2);
  }

  .text {
    margin: 0;
    padding: var(--qm-space-2);
    font-family: var(--qm-font-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .signs {
    display: flex;
    gap: var(--qm-space-2);
  }

  .signs span {
    padding: 0 var(--qm-space-2);
  }

  .was {
    background: color-mix(in srgb, var(--qm-danger) 12%, transparent);
  }

  .now {
    background: color-mix(in srgb, var(--qm-ok) 14%, transparent);
  }

  .change {
    display: grid;
    grid-template-columns: 5ch minmax(0, 1fr);
    gap: var(--qm-space-2);
    padding: 2px var(--qm-space-2);
    border-bottom: 1px solid var(--qm-border);
    font-family: var(--qm-font-mono);
  }

  .line {
    color: var(--qm-text-muted);
    text-align: right;
  }
</style>
