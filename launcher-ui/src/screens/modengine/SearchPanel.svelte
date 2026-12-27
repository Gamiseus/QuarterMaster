<script lang="ts">
  // Every line of the mod's files, or of the game's, that has a text.
  import { untrack } from "svelte";
  import { qm, t } from "../../lib/i18n.svelte";
  import { Button } from "../../components/ui";
  import type { EngineHit } from "../../lib/bindings";
  import { engine } from "../../lib/stores/engine.svelte";
  import { search } from "../../lib/stores/search.svelte";

  let input = $state<HTMLInputElement | null>(null);
  let list = $state<HTMLElement | null>(null);
  let current = $state<string | null>(null);

  $effect(() => {
    void search.asked;
    input?.select();
  });

  // Read again as it is typed, and as the mod's files change.
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void [search.text, search.caps, search.word, search.game, search.pattern, engine.folder];
    if (!search.game) void [engine.tree, engine.files.map((f) => f.text)];
    clearTimeout(timer);
    timer = setTimeout(() => untrack(() => void search.run().catch(() => {})), 150);
    return () => clearTimeout(timer);
  });

  const files = $derived.by(() => {
    const out: { path: string; hits: EngineHit[] }[] = [];
    for (const h of search.found?.hits ?? []) {
      if (out.at(-1)?.path !== h.path) out.push({ path: h.path, hits: [] });
      out.at(-1)?.hits.push(h);
    }
    return out;
  });
  const keyOf = (h: EngineHit) => `${h.path}:${h.line}`;

  function open(h: EngineHit) {
    // The first time it is only shown, to go on down the list; the second time the keys go there.
    const again = current === keyOf(h);
    current = keyOf(h);
    void search.show(h, search.game, again).catch(() => {});
  }

  function onkeydown(e: KeyboardEvent) {
    const by = ({ ArrowDown: 1, ArrowUp: -1 } as Record<string, number>)[e.key];
    if (e.key === "Escape") engine.panel = null;
    else if (e.key === "Enter" && e.target === input) list?.querySelector<HTMLElement>("button.go")?.click();
    else if (by) {
      const all = [...(list?.querySelectorAll<HTMLButtonElement>("button.go") ?? [])];
      const to = all.indexOf(document.activeElement as HTMLButtonElement) + by;
      if (to < 0) input?.focus();
      else all[to]?.focus();
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="search" {onkeydown}>
  <div class="bar" role="search">
    <input bind:this={input} type="search" spellcheck="false" placeholder={t("modengine.search.placeholder")} aria-label={t("modengine.search.placeholder")} bind:value={search.text} />
    <div class="qm-segments" role="group" aria-label={t("modengine.search.where")}>
      <button type="button" aria-pressed={!search.game} onclick={() => (search.game = false)}>{t("modengine.outline.in_this_mod")}</button>
      <button type="button" aria-pressed={search.game} onclick={() => (search.game = true)}>{t("modengine.search.the_game")}</button>
    </div>
    <label><input type="checkbox" class="qm-check" bind:checked={search.caps} /> {t("modengine.search.case")}</label>
    <label><input type="checkbox" class="qm-check" bind:checked={search.word} /> {t("modengine.search.word")}</label>
    <label title={t("modengine.search.pattern_title")}><input type="checkbox" class="qm-check" bind:checked={search.pattern} /> {t("modengine.search.pattern")}</label>
    {#if !search.game}
      <span class="swap">
        <input type="text" spellcheck="false" placeholder={t("modengine.search.into")} aria-label={t("modengine.search.into")} bind:value={search.into} />
        <Button size="sm" disabled={!search.found?.lines || search.replacing} onclick={() => void search.replace().catch(() => {})}>{t("modengine.search.replace_all")}</Button>
      </span>
    {/if}
    <span class="count" role="status">
      {#if search.wrong}<span class="wrong">{qm(search.wrong)}</span>{/if}
      {#if search.found && search.text}
        {search.found.lines === 0 ? t("modengine.search.nothing") : t("modengine.search.count", { count: search.found.lines, files: t("modengine.search.in_files", { count: search.found.files }) })}
        {#if search.found.lines > search.found.hits.length}{t("modengine.search.first", { count: search.found.hits.length })}{/if}
      {/if}
    </span>
  </div>
  <div class="hits" bind:this={list}>
    {#each files as f (f.path)}
      <section>
        <h3 class="qm-band"><span>{f.path}</span><span class="n">{f.hits.length}</span></h3>
        {#each f.hits as h (h.line)}
          <div class="hit">
          <button type="button" class="go" aria-current={current === keyOf(h) ? "true" : undefined} title={`${h.before}${h.hit}${h.after}`} onclick={() => open(h)}>
            <span class="line">{h.line}</span>
            <span class="text">{h.before}<mark>{h.hit}</mark>{h.after}</span>
          </button>
          {#if !search.game}<Button size="sm" variant="ghost" disabled={search.replacing} onclick={() => void search.replace(h).catch(() => {})}>{t("modengine.search.replace")}</Button>{/if}
          </div>
        {/each}
      </section>
    {/each}
  </div>
</div>

<style>
  .search {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-3);
    padding: var(--qm-space-1) var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
    font-size: var(--qm-text-12);
  }

  .swap {
    display: flex;
    flex: 0 1 20em;
    gap: var(--qm-space-1);
    min-width: 14em;
  }

  .bar input:is([type="search"], [type="text"]) {
    flex: 0 1 28em;
    min-width: 9em;
    min-height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
  }

  .bar label {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .count {
    color: var(--qm-text-muted);
  }

  .hits {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  section {
    content-visibility: auto;
    contain-intrinsic-size: auto 200px;
  }

  h3 {
    display: flex;
    position: sticky;
    top: 0;
    gap: var(--qm-space-2);
    margin: 0;
    padding: 2px var(--qm-space-3);
    background: linear-gradient(var(--qm-band), var(--qm-band)), var(--qm-panel);
    font-size: var(--qm-text-12);
    font-weight: 600;
  }

  .n {
    color: var(--qm-text-muted);
    font-weight: 400;
  }

  .hit {
    display: flex;
    align-items: center;
    padding-right: var(--qm-space-3);
  }

  .wrong {
    color: var(--qm-danger);
  }

  .hits .go {
    display: grid;
    flex: 1;
    min-width: 0;
    grid-template-columns: 5ch minmax(0, 1fr);
    gap: var(--qm-space-2);
    padding: 2px var(--qm-space-3);
    border: 0;
    background: none;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    text-align: left;
  }

  .hits .go:hover {
    background: var(--qm-hover);
  }

  .hits .go[aria-current] {
    background: var(--qm-raised);
  }

  .hits .go:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  .line {
    color: var(--qm-text-muted);
    text-align: right;
  }

  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: pre;
  }

  mark {
    border-radius: 2px;
    background: color-mix(in srgb, var(--qm-warn) 35%, transparent);
    color: inherit;
  }
</style>
