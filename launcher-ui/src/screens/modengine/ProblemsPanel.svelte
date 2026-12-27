<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { IconChevronDown, IconDanger, IconInfo, IconWarn } from "../../components/icons";
  import { Button, Menu } from "../../components/ui";
  import type { DiagnosticFix, EngineDiagnostic } from "../../lib/bindings";
  import { fixed, languageOf, plainWord } from "../../lib/engine/text";
  import { engine } from "../../lib/stores/engine.svelte";
  import { outline } from "../../lib/stores/outline.svelte";

  let filter = $state("");
  /** The sorts left out by hand. */
  let hidden = $state<Partial<Record<EngineDiagnostic["severity"], boolean>>>({});
  let list = $state<HTMLElement | null>(null);

  const problems = $derived(outline.problems);
  const count = (s: EngineDiagnostic["severity"]) => problems.filter((d) => d.severity === s).length;
  const q = $derived(filter.trim().toLowerCase());
  const shown = $derived(problems.filter((d) => !hidden[d.severity] && (!q || `${d.path} ${qm(d.message)}`.toLowerCase().includes(q))));
  const files = $derived.by(() => {
    const out: { path: string | null; count: number; same: { said: string; all: EngineDiagnostic[] }[] }[] = [];
    for (const d of shown) {
      if (out.at(-1)?.path !== d.path) out.push({ path: d.path, count: 0, same: [] });
      const f = out[out.length - 1];
      f.count++;
      // The place a message starts with aside, many say the same.
      const said = split(d)[1];
      const like = f.same.find((s) => s.said === said && s.all[0].severity === d.severity);
      if (like) like.all.push(d);
      else f.same.push({ said, all: [d] });
    }
    return out;
  });
  /** A message as the place it starts with, without the file's name, and the rest. */
  function split(d: EngineDiagnostic): [string, string] {
    const m = /^([^\s:]+): ([^]+)$/.exec(qm(d.message));
    return m ? [m[1].replace(`${d.path}.`, ""), m[2]] : ["", qm(d.message)];
  }
  /** This many of a kind are one row that opens. */
  const MANY = 4;
  const file = $derived(engine.view === "files" ? engine.activeFile : null);

  /** The repairs that still fit the text as it is now. */
  const fixesOf = (d: EngineDiagnostic): DiagnosticFix[] => {
    const f = engine.files.find((x) => x.path === d.path);
    return d.fixes.filter((x) => !f || fixed(f.text, d.line, x.old, x.new) !== f.text);
  };

  /** Repairs each at its line, all as one step. */
  async function fix(all: { d: EngineDiagnostic; fix: DiagnosticFix }[]) {
    const texts = new Map<string, string>();
    for (const x of all) {
      if (!x.d.path) continue;
      const text = texts.get(x.d.path) ?? (await engine.textOf(x.d.path));
      if (text !== null) texts.set(x.d.path, fixed(text, x.d.line, x.fix.old, x.fix.new));
    }
    await engine.put([...texts].map(([path, text]) => ({ path, text })));
  }

  function onkeydown(e: KeyboardEvent) {
    const by = ({ ArrowDown: 1, ArrowUp: -1 } as Record<string, number>)[e.key];
    if (!by) return;
    e.preventDefault();
    const all = [...(list?.querySelectorAll<HTMLElement>(".problem:not(:disabled)") ?? [])];
    all[Math.max(0, all.indexOf(document.activeElement as HTMLElement) + by)]?.focus();
  }

  const SORTS = $derived([
    ["error", t("modengine.common.errors", { count: count("error") })],
    ["warning", t("modengine.common.warnings", { count: count("warning") })],
    ["info", t("modengine.problems.notes", { count: count("info") })],
  ] as const);
</script>

<section class="problems" aria-label={t("modengine.editor_pane.problems")}>
  {#if engine.lint}
    <p class="note">
      {#if engine.lint.game_checked}
        {engine.lint.zero_match_patches > 0
          ? t("modengine.editor_pane.last_check_none", { count: engine.lint.patch_count, matched: engine.lint.matched_patches, none: engine.lint.zero_match_patches })
          : t("modengine.editor_pane.last_check", { count: engine.lint.patch_count, matched: engine.lint.matched_patches })}
        {#if engine.lint.patch_count > engine.lint.matched_patches + engine.lint.zero_match_patches}{t("modengine.problems.not_counted", { count: engine.lint.patch_count - engine.lint.matched_patches - engine.lint.zero_match_patches })}{/if}
      {:else}
        {t("modengine.editor_pane.last_check_no_game")}
      {/if}
    </p>
  {/if}
  {#if file && languageOf(file.path) === "lua" && !file.luaChecked}
    <p class="note">{t("modengine.editor_pane.lua_is_checked_with_the")}</p>
  {/if}
  {#if problems.length === 0}
    <p class="note">{engine.linting ? t("common.checking") : engine.lint ? t("common.none") : t("modengine.problems.none_typed")}</p>
    {#if !engine.linting && !engine.lint}<p class="note"><Button size="sm" onclick={() => void engine.runLint()}>{t("modengine.mod_engine_screen.check")}</Button></p>{/if}
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div bind:this={list} {onkeydown}>
    <div class="bar">
      <input class="qm-field" type="search" placeholder={t("modengine.outline.filter")} aria-label={t("modengine.outline.filter")} bind:value={filter} />
      {#each SORTS as [s, label] (s)}
        {#if count(s) > 0}<label><input type="checkbox" class="qm-check" bind:checked={() => !hidden[s], (v) => (hidden = { ...hidden, [s]: !v })} /> {label}</label>{/if}
      {/each}
      {#if shown.length === 0}<span class="muted" role="status">{t("modengine.outline.nothing_found")}</span>{/if}
    </div>
    {#snippet icon(s: EngineDiagnostic["severity"])}
      <span class="icon" aria-hidden="true">
        {#if s === "error"}<IconDanger />{:else if s === "warning"}<IconWarn />{:else}<IconInfo />{/if}
      </span>
      <span class="qm-visually-hidden">{s}:</span>
    {/snippet}
    {#snippet one(d: EngineDiagnostic, place = false)}
          <button type="button" class={["problem", `s-${d.severity}`]} disabled={!d.path} onclick={() => outline.goTo(d)}>
            {@render icon(d.severity)}
            <span class="message">{(place && split(d)[0]) || qm(d.message)}</span>
            <span class="where">{d.line ?? ""}</span>
          </button>
          {@const fixes = fixesOf(d)}
          {#if fixes.length === 1}
            <Button size="sm" onclick={() => void fix([{ d, fix: fixes[0] }]).catch(() => {})}>{t("modengine.problems.change_to", { to: plainWord(fixes[0].new) })}</Button>
          {:else if fixes.length > 1}
            <Menu label={t("modengine.problems.change")} align="end" items={fixes.map((x) => ({ label: plainWord(x.new), onselect: () => void fix([{ d, fix: x }]).catch(() => {}) }))}>
              {#snippet trigger({ props })}<Button {...props} size="sm">{t("modengine.problems.change")} <IconChevronDown /></Button>{/snippet}
            </Menu>
          {/if}
          {#if d.feature}
            <Button size="sm" onclick={() => d.feature && void engine.addFeatures([d.feature]).catch(() => {})}>{t("modengine.problems.turn_on", { feature: d.feature })}</Button>
          {/if}
    {/snippet}
    {#each files as f (f.path)}
    <h3 class="qm-band"><span>{f.path ?? t("modengine.editor_pane.the_mod")}</span><span class="muted">{f.count}</span></h3>
    <ul>
      {#each f.same as s (`${s.all[0].severity}|${s.said}`)}
        {#if s.all.length < MANY}
          {#each s.all as d, i (i)}<li>{@render one(d)}</li>{/each}
        {:else}
          {@const able = s.all.filter((d) => fixesOf(d).length === 1)}
          <li class="many">
            <details>
              <summary class={["problem", `s-${s.all[0].severity}`]}>
                {@render icon(s.all[0].severity)}
                <span class="message">{s.said}</span>
                <span class="where">{t("modengine.problems.places", { count: s.all.length })} <span class="fold"><IconChevronDown /></span></span>
              </summary>
              {#if able.length > 1}
                <p class="note"><Button size="sm" onclick={() => void fix(able.map((d) => ({ d, fix: fixesOf(d)[0] }))).catch(() => {})}>{t("modengine.problems.change_all", { count: able.length })}</Button></p>
              {/if}
              <ul>
                {#each s.all as d, i (i)}<li>{@render one(d, true)}</li>{/each}
              </ul>
            </details>
          </li>
        {/if}
      {/each}
    </ul>
    {/each}
    </div>
  {/if}
</section>

<style>
  .problems {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .note {
    margin: 0;
    padding: var(--qm-space-1) var(--qm-space-3);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-3);
    padding: var(--qm-space-1) var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
    font-size: var(--qm-text-12);
  }

  .bar input[type="search"] {
    flex: 0 1 20em;
    min-width: 9em;
  }

  .bar label {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .muted {
    color: var(--qm-text-muted);
    font-weight: 400;
  }

  h3 {
    display: flex;
    position: sticky;
    top: 0;
    z-index: 1;
    gap: var(--qm-space-2);
    margin: 0;
    padding: 2px var(--qm-space-3);
    background: linear-gradient(var(--qm-band), var(--qm-band)), var(--qm-panel);
    font-size: var(--qm-text-12);
    font-weight: 600;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    padding-right: var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
  }

  .many {
    display: block;
    padding-right: 0;
  }

  .many li {
    padding-left: var(--qm-space-5);
    background: var(--qm-canvas);
  }

  .fold {
    display: inline-flex;
    vertical-align: middle;
  }

  details[open] .fold {
    transform: rotate(180deg);
  }

  summary {
    cursor: pointer;
  }

  .problem {
    display: grid;
    flex: 1;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: baseline;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: var(--qm-row-h);
    padding: var(--qm-space-1) var(--qm-space-3);
    border: 0;
    background: none;
    font-size: var(--qm-text-13);
    text-align: left;
  }

  .problem:hover:not(:disabled) {
    background: var(--qm-hover);
  }

  .problem:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  .message,
  .where {
    overflow-wrap: anywhere;
  }

  .icon {
    display: inline-flex;
    align-self: center;
  }

  .s-error .icon {
    color: var(--qm-danger);
  }

  .s-warning .icon {
    color: var(--qm-warn);
  }

  .s-info .icon {
    color: var(--qm-info);
  }

  .where {
    color: var(--qm-text-muted);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }
</style>
