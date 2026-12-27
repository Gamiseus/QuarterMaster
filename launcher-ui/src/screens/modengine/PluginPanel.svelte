<script lang="ts">
  // A panel a plugin describes, drawn with QM Engine's own controls. What is pressed or typed
  // goes to the plugin, which answers with the panel as it is then.
  import { t } from "../../lib/i18n.svelte";
  import { IconReset } from "../../components/icons";
  import type { PanelRow } from "../../lib/engine/plugins";
  import { plugins } from "../../lib/stores/plugins.svelte";

  interface Props {
    id: string;
    name: string;
    label: string;
  }

  let { id, name, label }: Props = $props();

  const rows = $derived(plugins.live[id]?.panels[name] ?? []);
  type Numbers = Extract<PanelRow, { kind: "number" }>[];
  /** Numbers that follow each other stand side by side where there is room. */
  const parts = $derived.by(() => {
    const out: ({ numbers: Numbers } | { row: PanelRow })[] = [];
    for (const r of rows) {
      const last = out.at(-1);
      if (r.kind === "number" && last && "numbers" in last) last.numbers.push(r);
      else out.push(r.kind === "number" ? { numbers: [r] } : { row: r });
    }
    return out;
  });

  const press = (item: string, button = 1) => plugins.send(id, { type: "press", panel: name, id: item, button });
  const set = (item: string, value: string) => plugins.send(id, { type: "set", panel: name, id: item, value });
  const step = (item: string, value: number) => plugins.send(id, { type: "step", panel: name, id: item, value });

  function keys(e: KeyboardEvent & { currentTarget: HTMLInputElement }, item: string, value: string) {
    if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      e.preventDefault();
      step(item, (e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 5 : 1));
    } else if (e.key === "Enter") e.currentTarget.blur();
    else if (e.key === "Escape") {
      e.currentTarget.value = value;
      e.currentTarget.blur();
    }
  }

  // Dragging a number's name sideways changes it: a step for every four pixels.
  let drag: { item: string; x: number; done: number } | null = null;
  function down(e: PointerEvent & { currentTarget: HTMLElement }, item: string) {
    if (e.button !== 0) return;
    drag = { item, x: e.clientX, done: 0 };
    e.currentTarget.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!drag) return;
    const now = Math.round((e.clientX - drag.x) / 4);
    if (now === drag.done) return;
    step(drag.item, now - drag.done);
    drag.done = now;
  }
</script>

<section class={["panel", { top: name === "top" }]} aria-label={label} data-plugin-panel={id}>
  {#each parts as p, i (i)}
    {#if "numbers" in p}
      <div class="numbers">
        {#each p.numbers as r (r.id)}
          <div class={["number", { wide: !!r.note }]} title={r.tip}>
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <span class={["name", { changed: r.changed }]} onpointerdown={(e) => down(e, r.id)} onpointermove={move} onpointerup={() => (drag = null)} onpointercancel={() => (drag = null)}>{r.label}</span>
            {#if r.note}<small class={{ counts: r.counts }}>{r.note}</small>{/if}
            <span class={["box", { changed: r.changed }]}>
              <input type="text" inputmode="decimal" aria-label={r.label} value={r.value} onfocus={(e) => e.currentTarget.select()} onkeydown={(e) => keys(e, r.id, r.value)} onchange={(e) => set(r.id, e.currentTarget.value)} />
              {#if r.unit}<i>{r.unit}</i>{/if}
              {#if r.clear && r.changed}<button type="button" aria-label={t("common.reset")} title={t("common.reset")} onclick={() => press(r.id, 2)}><IconReset /></button>{/if}
            </span>
          </div>
        {/each}
      </div>
    {:else if p.row.kind === "head"}<h3 class="qm-band">{p.row.text}</h3>
    {:else if p.row.kind === "title"}<h2 title={p.row.text}>{p.row.text}{#if p.row.note}<small>{p.row.note}</small>{/if}</h2>
    {:else if p.row.kind === "text"}<p class={p.row.tone}>{p.row.text}</p>
    {:else if p.row.kind === "line"}<hr />
    {:else if p.row.kind === "buttons"}
      <div class="buttons">
        {#each p.row.items as b (b.id)}
          <button type="button" aria-pressed={b.on} disabled={b.off} title={b.tip} onclick={() => press(b.id)} oncontextmenu={(e) => (e.preventDefault(), press(b.id, 2))}>{b.label}</button>
        {/each}
      </div>
    {:else if p.row.kind === "field"}
      {@const r = p.row}
      <label class="field" title={r.tip}><span>{r.label}</span><input type="text" spellcheck="false" value={r.value} onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()} onchange={(e) => set(r.id, e.currentTarget.value)} /></label>
    {:else if p.row.kind === "check"}
      {@const r = p.row}
      <label class="check" title={r.tip}><input type="checkbox" checked={r.on} onchange={(e) => set(r.id, e.currentTarget.checked ? "on" : "")} /><span>{r.label}</span></label>
    {:else if p.row.kind === "color"}
      {@const r = p.row}
      <label class="field" title={r.tip}><span>{r.label}</span><input type="color" value={r.value} onchange={(e) => set(r.id, e.currentTarget.value)} /></label>
    {:else if p.row.kind === "choice"}
      {@const r = p.row}
      <label class={["field", { bare: !r.label }]} title={r.tip}>
        {#if r.label}<span>{r.label}</span>{/if}
        <select aria-label={r.label || r.tip} value={r.value} onchange={(e) => set(r.id, e.currentTarget.value)}>{#each r.options as o (o.value)}<option value={o.value}>{o.label}</option>{/each}</select>
      </label>
    {:else if p.row.kind === "item"}
      {@const r = p.row}
      <button type="button" class={["item", { dim: r.dim }]} aria-current={r.on ? "true" : undefined} title={r.tip} style:padding-left={`calc(var(--qm-space-3) + ${(r.deep ?? 0) * 0.8}em)`} onclick={() => press(r.id)}>
        <span>{r.text}</span>{#if r.right}<small>{r.right}</small>{/if}
      </button>
    {/if}
  {/each}
</section>

<style>
  .panel {
    flex: 1;
    min-width: 0;
    min-height: 0;
    padding-bottom: var(--qm-space-3);
    overflow: hidden auto;
    font-size: var(--qm-text-13);
  }

  h2,
  p,
  .numbers,
  .buttons,
  .field {
    margin: 0;
    padding: var(--qm-space-1) var(--qm-space-3);
  }

  h2 {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0 var(--qm-space-3);
    padding-top: var(--qm-space-2);
    overflow-wrap: anywhere;
  }

  small {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    font-weight: normal;
  }

  hr {
    margin: var(--qm-space-2) 0;
    border: 0;
    border-top: 1px solid var(--qm-border);
  }

  p.dim {
    color: var(--qm-text-muted);
  }

  p.good {
    color: var(--qm-ok);
  }

  p.bad {
    color: var(--qm-danger);
  }

  p.set,
  small.counts {
    color: var(--qm-warn);
  }

  .numbers {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(9.5em, 100%), 1fr));
    gap: var(--qm-space-1) var(--qm-space-3);
  }

  .number {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(4.6em, 5.4em);
    align-items: center;
    gap: var(--qm-space-2);
  }

  /* With words beside it, it has a line of its own. */
  .number.wide {
    grid-column: 1 / -1;
    grid-template-columns: auto minmax(0, 1fr) minmax(4.6em, 5.4em);
  }

  .number small {
    overflow: hidden;
    text-align: right;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name {
    overflow: hidden;
    color: var(--qm-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: ew-resize;
    touch-action: none;
    user-select: none;
  }

  .name.changed {
    color: var(--qm-text);
  }

  .box {
    display: flex;
    align-items: center;
    min-height: calc(var(--qm-row-h) - 4px);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
  }

  .box:focus-within {
    box-shadow: var(--qm-focus-ring);
  }

  .box input {
    flex: 1;
    width: 0;
    min-width: 0;
    padding: 0 4px;
    border: 0;
    outline: 0;
    background: none;
    color: var(--qm-text-muted);
    font: inherit;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .box.changed input {
    color: var(--qm-text);
    font-weight: 600;
  }

  .box i {
    padding-right: 4px;
    color: var(--qm-text-muted);
    font-style: normal;
  }

  .box button {
    display: grid;
    flex: none;
    place-items: center;
    padding: 0 3px;
    border: 0;
    background: none;
    color: var(--qm-text-muted);
  }

  .box button :global(.qm-icon) {
    width: 12px;
    height: 12px;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1);
  }

  .buttons button {
    flex: 1 1 auto;
    min-height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: none;
    color: var(--qm-text);
  }

  .buttons button:hover:enabled {
    background: var(--qm-hover);
  }

  .buttons button[aria-pressed="true"] {
    background: var(--qm-raised);
    box-shadow: inset 0 -2px var(--qm-accent);
  }

  .buttons button:disabled {
    color: var(--qm-text-muted);
    opacity: 0.6;
  }

  .field {
    display: grid;
    grid-template-columns: minmax(5em, auto) minmax(0, 1fr);
    align-items: center;
    gap: var(--qm-space-2);
  }

  .field.bare {
    grid-template-columns: minmax(0, 1fr);
  }

  .field span {
    color: var(--qm-text-muted);
  }

  .field :is(input, select) {
    min-width: 0;
    min-height: calc(var(--qm-row-h) - 4px);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
  }

  .field input[type="color"] {
    width: 100%;
    height: calc(var(--qm-row-h) - 4px);
    padding: 2px;
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    min-height: calc(var(--qm-row-h) - 4px);
    padding: 0 var(--qm-space-3);
  }

  .check input {
    margin: 0;
    accent-color: var(--qm-accent);
  }

  /* Over the view: one line of what is used most, in as many rows as it needs. */
  .top {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 var(--qm-space-1);
    padding: 2px var(--qm-space-2);
    border-bottom: 1px solid var(--qm-border);
    overflow: visible;
  }

  .top :is(.numbers, .buttons, .field, .check) {
    padding: 2px;
  }

  .top :is(.numbers, .number, .field) {
    display: flex;
  }

  .top .name {
    overflow: visible;
  }

  .top .box {
    width: 5em;
  }

  .top .buttons {
    gap: 0;
  }

  .top .buttons button {
    border-radius: 0;
  }

  .top .buttons button + button {
    border-left: 0;
  }

  .top .buttons button:first-child {
    border-radius: var(--qm-radius-sm) 0 0 var(--qm-radius-sm);
  }

  .top .buttons button:last-child {
    border-radius: 0 var(--qm-radius-sm) var(--qm-radius-sm) 0;
  }

  .top .buttons button:only-child {
    border-radius: var(--qm-radius-sm);
  }

  .top .field input[type="color"] {
    width: 3em;
  }

  .top hr {
    align-self: stretch;
    margin: 2px var(--qm-space-1);
    border: 0;
    border-left: 1px solid var(--qm-border);
  }

  .item {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--qm-space-2);
    width: 100%;
    min-height: calc(var(--qm-row-h) - 4px);
    padding-right: var(--qm-space-2);
    border: 0;
    background: none;
    color: var(--qm-text);
    text-align: left;
  }

  .item span {
    flex: 1 0 auto;
    max-width: 100%;
    overflow-wrap: anywhere;
  }

  .item small {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .item.dim {
    color: var(--qm-text-muted);
  }

  .item:hover {
    background: var(--qm-hover);
  }

  .item[aria-current="true"] {
    background: var(--qm-raised);
    color: var(--qm-text);
  }
</style>
