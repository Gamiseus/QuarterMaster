<script lang="ts">
  // Lua typed into the test that runs, and what came back.
  import { tick } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import { Button, IconButton, Menu } from "../../components/ui";
  import { IconSaves, IconTrash } from "../../components/icons";
  import { layout } from "../../lib/stores/layout.svelte";
  import { live } from "../../lib/stores/live.svelte";

  let code = $state("");
  /** How far back Up went; 0 is the line being typed. */
  let back = 0;
  /** What was being typed before Up, for the way back. */
  let draft = "";
  let list = $state<HTMLElement | null>(null);

  $effect(() => {
    void live.lines.map((l) => l.ok);
    void tick().then(() => list?.scrollTo({ top: list.scrollHeight }));
  });

  function run() {
    if (!live.ready || !code.trim()) return;
    void live.run(code);
    code = "";
    back = 0;
  }

  const keep = (line: string) => (layout.testKept = layout.testKept.includes(line) ? layout.testKept.filter((l) => l !== line) : [...layout.testKept, line]);

  function onkeydown(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) {
    const el = e.currentTarget;
    if (e.key === "Enter" && !e.shiftKey) run();
    // In a text of several lines the arrows go along those first.
    else if (e.key === "ArrowUp" && !el.value.slice(0, el.selectionStart).includes("\n") && back < live.typed.length) {
      if (back === 0) draft = code;
      code = live.typed.at(-++back) ?? "";
    }
    else if (e.key === "ArrowDown" && !el.value.slice(el.selectionEnd).includes("\n") && back > 0) code = --back === 0 ? draft : (live.typed.at(-back) ?? "");
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<section class="console" aria-label={t("modengine.live.console")}>
  <header class="qm-band">
    <h3 title={t("modengine.live.names")}>{t("modengine.live.console")}</h3>
    <span class="heads">
    {#if layout.testKept.length > 0}
      <Menu label={t("modengine.live.kept")} align="end" items={layout.testKept.map((l) => ({ label: l, disabled: !live.ready, onselect: () => void live.run(l) }))}>
        {#snippet trigger({ props })}<Button {...props} size="sm" variant="ghost">{t("modengine.live.kept")}</Button>{/snippet}
      </Menu>
    {/if}
    {#if live.lines.length > 0}<Button size="sm" variant="ghost" onclick={() => live.clear()}>{t("modengine.live.clear")}</Button>{/if}
    </span>
  </header>
  <ol bind:this={list}>
    {#each live.lines as l (l.seq)}
      <li>
        {#if l.said}<strong>{l.code}</strong>
        {:else}
          {@const kept = layout.testKept.includes(l.code)}
          <div class="ran">
            <button type="button" title={l.code} onclick={() => (code = l.code)}>{l.code}</button>
            <IconButton icon={kept ? IconTrash : IconSaves} label={kept ? t("modengine.live.forget") : t("modengine.live.keep")} onclick={() => keep(l.code)} />
          </div>
        {/if}
        {#if l.ok === null}<p class="qm-muted" role="status">{t("modengine.live.waiting")}</p>
        {:else}<pre class={{ bad: !l.ok }}>{l.text || t("modengine.live.nothing")}</pre>{/if}
      </li>
    {:else}
      <li class="qm-muted">{t("modengine.live.names")}</li>
    {/each}
  </ol>
  <div class="ask">
    <textarea rows={Math.min(8, code.split("\n").length)} spellcheck="false" placeholder={t("modengine.live.placeholder")} aria-label={t("modengine.live.console")} disabled={!live.ready} bind:value={code} {onkeydown}></textarea>
    <Button size="sm" disabled={!live.ready || !code.trim()} onclick={run}>{t("modengine.live.run")}</Button>
  </div>
</section>

<style>
  .console {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 7em;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
    font-size: var(--qm-text-12);
  }

  header {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    padding: 0 var(--qm-space-2);
  }

  h3 {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  ol {
    position: relative;
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: var(--qm-space-1) var(--qm-space-2);
    overflow: auto;
    list-style: none;
  }

  li + li {
    margin-top: var(--qm-space-1);
  }

  li p {
    margin: 0;
  }

  .heads,
  .ran {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
    min-width: 0;
  }

  .ran {
    justify-content: space-between;
  }

  .ran > button {
    min-width: 0;
    padding: 0;
    overflow: hidden;
    border: 0;
    background: none;
    color: var(--qm-accent-text);
    font-family: var(--qm-font-mono);
    font-size: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  pre {
    margin: 0;
    font-family: var(--qm-font-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .bad {
    color: var(--qm-danger);
  }

  .ask {
    display: flex;
    flex: none;
    align-items: end;
    gap: var(--qm-space-1);
    padding: var(--qm-space-1);
    border-top: 1px solid var(--qm-border);
  }

  textarea {
    flex: 1;
    min-width: 0;
    resize: none;
    padding: var(--qm-space-1) var(--qm-space-2);
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
    color: var(--qm-text);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }
</style>
