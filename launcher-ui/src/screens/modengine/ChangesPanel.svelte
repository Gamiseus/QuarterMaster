<script lang="ts">
  // What is not saved yet, place by place, each of which can be put back.
  import { t } from "../../lib/i18n.svelte";
  import { Button } from "../../components/ui";
  import { changesOf, takeBack, type Change } from "../../lib/engine/changes";
  import { engine, isDirty } from "../../lib/stores/engine.svelte";
  import { unsavedWork } from "../../lib/stores/unsaved.svelte";

  /** More lines of one place than this are only counted. */
  const LINES = 12;

  let list = $state<HTMLElement | null>(null);
  const files = $derived(engine.files.filter(isDirty).map((f) => ({ file: f, changes: changesOf(f.savedText, f.text) })));
  const others = $derived(unsavedWork().filter((w) => w.view !== null));

  const put = (path: string, text: string) => void engine.put([{ path, text }]).catch(() => {});

  async function show(path: string, c: Change) {
    await engine.open(path);
    engine.jumpTo(path, c.line, null, false);
  }

  function onkeydown(e: KeyboardEvent) {
    const by = ({ ArrowDown: 1, ArrowUp: -1 } as Record<string, number>)[e.key];
    if (e.key === "Escape") engine.panel = null;
    else if (by) {
      const all = [...(list?.querySelectorAll<HTMLButtonElement>(".place") ?? [])];
      all[Math.max(0, all.indexOf(document.activeElement as HTMLButtonElement) + by)]?.focus();
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="changes" bind:this={list} {onkeydown}>
  {#each others as w (w.view)}
    <section>
      <h3 class="qm-band"><span class="path">{w.name}</span><Button size="sm" variant="ghost" onclick={() => w.view && engine.show(w.view)}>{t("common.open")}</Button></h3>
    </section>
  {/each}
  {#each files as { file, changes } (file.path)}
    <section>
      <h3 class="qm-band">
        <span class="path">{file.path}</span>
        <Button size="sm" variant="ghost" onclick={() => put(file.path, file.savedText)}>{t("modengine.changes.all_back")}</Button>
      </h3>
      {#each changes as c (`${c.line}:${c.was.length}:${c.now.length}`)}
        <div class="change">
          <button type="button" class="place" title={t("modengine.outline.go_to_lines")} onclick={() => void show(file.path, c).catch(() => {})}>
            <span class="line">{c.line}</span>
            <span class="code">
              {#each c.was.slice(0, LINES) as l, i (i)}<span class="was"><span class="sign" aria-hidden="true">-</span>{l}</span>{/each}
              {#if c.was.length > LINES}<span class="more">{t("modengine.changes.more_lines", { count: c.was.length - LINES })}</span>{/if}
              {#each c.now.slice(0, LINES) as l, i (i)}<span class="now"><span class="sign" aria-hidden="true">+</span>{l}</span>{/each}
              {#if c.now.length > LINES}<span class="more">{t("modengine.changes.more_lines", { count: c.now.length - LINES })}</span>{/if}
            </span>
          </button>
          <Button size="sm" variant="ghost" onclick={() => put(file.path, takeBack(file.text, c))}>{t("modengine.changes.back")}</Button>
        </div>
      {/each}
    </section>
  {/each}
</div>

<style>
  .changes {
    flex: 1;
    min-height: 0;
    overflow: auto;
    font-size: var(--qm-text-12);
  }

  h3 {
    display: flex;
    position: sticky;
    top: 0;
    z-index: 1;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-2);
    margin: 0;
    padding: 2px var(--qm-space-3);
    background: linear-gradient(var(--qm-band), var(--qm-band)), var(--qm-panel);
    font-size: var(--qm-text-12);
    font-weight: 600;
  }

  .path {
    overflow-wrap: anywhere;
  }

  .change {
    display: flex;
    align-items: flex-start;
    gap: var(--qm-space-2);
    padding-right: var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
  }

  .place {
    display: grid;
    flex: 1;
    grid-template-columns: 5ch minmax(0, 1fr);
    gap: var(--qm-space-2);
    min-width: 0;
    padding: 2px 0 2px var(--qm-space-3);
    border: 0;
    background: none;
    color: var(--qm-text);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    text-align: left;
  }

  .place:hover {
    background: var(--qm-hover);
  }

  .place:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  .line {
    color: var(--qm-text-muted);
    text-align: right;
  }

  .code {
    display: block;
    min-width: 0;
  }

  .was,
  .now,
  .more {
    display: block;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .sign {
    display: inline-block;
    width: 2ch;
  }

  .was {
    background: color-mix(in srgb, var(--qm-danger) 12%, transparent);
  }

  .now {
    background: color-mix(in srgb, var(--qm-ok) 14%, transparent);
  }

  .more {
    color: var(--qm-text-muted);
  }
</style>
