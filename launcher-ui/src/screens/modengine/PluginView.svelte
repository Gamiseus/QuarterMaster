<script lang="ts">
  // The view of a plugin: its own window lies over the middle of this page and draws there. The
  // list beside it is described by the plugin; the keys stay with the page, which hands them on.
  import { untrack } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import { Button, Splitter } from "../../components/ui";
  import type { PluginPlace } from "../../lib/bindings";
  import { keyName } from "../../lib/engine/plugins";
  import { app } from "../../lib/stores/app.svelte";
  import { layout } from "../../lib/stores/layout.svelte";
  import { plugins } from "../../lib/stores/plugins.svelte";
  import PainterDialog from "./PainterDialog.svelte";
  import PluginPanel from "./PluginPanel.svelte";

  let { id }: { id: string } = $props();

  /** Boxes that open over the page and must be seen above the plugin's window. */
  const OVER = ".qm-menu-content, [data-bits-floating-content-wrapper], [role='listbox'][data-state='open'], .toasts > *";
  /** Keys that are QM Engine's, also while the view has them. */
  const OURS = new Set(["s", "n", "w", "p", "z", "y"]);

  const live = $derived(plugins.live[id]);
  const info = $derived(plugins.info(id));
  const side = $derived((live?.panels.side?.length ?? 0) > 0);
  const scale = $derived(app.settings?.text_scale ?? 1);
  let width = $state(0);
  let box = $state<HTMLElement | null>(null);
  const maxSide = $derived(Math.max(150, Math.round(width * 0.35)));

  $effect(() => {
    const plugin = id;
    untrack(() => void plugins.start(plugin));
  });

  // Where the window is, followed frame by frame: panes move, menus open.
  $effect(() => {
    const plugin = id;
    if (!live?.ready || !box) return;
    const el = box;
    let last = "";
    let frame = 0;
    const px = (r: DOMRect): [number, number, number, number] => {
      const d = window.devicePixelRatio;
      const x = Math.round(r.left * d);
      const y = Math.round(r.top * d);
      return [x, y, Math.round(r.right * d) - x, Math.round(r.bottom * d) - y];
    };
    const look = () => {
      frame = requestAnimationFrame(look);
      const r = el.getBoundingClientRect();
      const [x, y, w, h] = px(r);
      const place: PluginPlace | null = document.querySelector("dialog[open], [role='dialog'], [role='alertdialog']") ? null : { x, y, width: w, height: h, holes: [] };
      if (place) {
        for (const o of document.querySelectorAll(OVER)) {
          const q = o.getBoundingClientRect();
          if (q.width > 0 && q.left < r.right && q.right > r.left && q.top < r.bottom && q.bottom > r.top) place.holes.push(px(q));
        }
      }
      const now = JSON.stringify(place);
      if (now === last) return;
      last = now;
      plugins.place(plugin, place);
    };
    plugins.send(plugin, { type: "seen", value: true });
    look();
    return () => {
      cancelAnimationFrame(frame);
      plugins.send(plugin, { type: "seen", value: false });
      plugins.place(plugin, null);
    };
  });

  function held(e: KeyboardEvent | null) {
    const keys = e ? { ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey } : {};
    plugins.send(id, { type: "held", keys });
  }

  function key(e: KeyboardEvent, down: boolean) {
    if (!live?.ready || document.querySelector("dialog[open], [role='menu']")) return;
    held(e);
    const at = e.target as HTMLElement | null;
    if (at !== box && at !== document.body) return;
    const mod = e.ctrlKey || e.metaKey;
    if (["Control", "Shift", "Alt", "Meta", "F5", "F7", "Tab"].includes(e.key) || (mod && OURS.has(e.key.toLowerCase()))) return;
    e.preventDefault();
    plugins.send(id, { type: "key", key: keyName(e.key), down, again: e.repeat });
    if (down && e.key.length === 1 && !mod) plugins.send(id, { type: "text", text: e.key });
  }
</script>

<svelte:window onkeydown={(e) => key(e, true)} onkeyup={(e) => key(e, false)} onblur={() => held(null)} />

<PainterDialog />

<div class="plugin" bind:clientWidth={width}>
  {#if side}
    <aside style:width={`${Math.min(layout.side * scale, maxSide)}px`}><PluginPanel {id} name="side" label={live?.state.title ?? info?.name ?? id} /></aside>
    <Splitter bind:value={() => Math.min(layout.side * scale, maxSide), (v) => (layout.side = v / scale)} min={120} max={maxSide} label={t("modengine.plugins.list_width")} onreset={() => (layout.side = 190)} />
  {/if}
  <div class="view">
    {#if (live?.panels.top?.length ?? 0) > 0}<PluginPanel {id} name="top" label={t("modengine.plugins.tools")} />{/if}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="window" bind:this={box} data-plugin-view tabindex="0" role="application" aria-label={live?.state.title ?? info?.name ?? id}>
      {#if live && live.died !== null}
        <div class="stopped" role="alert">
          <p>{t("modengine.plugins.stopped", { name: info?.name ?? id })}</p>
          {#if live.died}<pre>{live.died}</pre>{/if}
          <Button onclick={() => void plugins.restart(id)}>{t("modengine.plugins.restart")}</Button>
        </div>
      {:else if !live?.ready}
        <p class="wait" role="status">{t("modengine.plugins.starting", { name: info?.name ?? id })}</p>
      {/if}
    </div>
    <!-- Also with nothing to say: a line that came and went would move what is under the mouse. -->
    {#if live?.ready}<p class={["hint", live.state.tone]} title={live.state.hint}>{live.state.hint || "\u00a0"}</p>{/if}
  </div>
</div>

<style>
  .plugin {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  aside {
    display: flex;
    flex: none;
    min-width: 0;
    background: var(--qm-canvas);
  }

  .view {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .window {
    display: grid;
    flex: 1;
    place-items: center;
    min-height: 0;
    outline: 0;
    background: var(--qm-code);
  }

  .stopped {
    display: grid;
    gap: var(--qm-space-3);
    justify-items: start;
    max-width: min(70ch, 90%);
  }

  .stopped p,
  .wait {
    margin: 0;
  }

  .stopped pre {
    max-width: 100%;
    max-height: 12em;
    margin: 0;
    overflow: auto;
    font-size: var(--qm-text-12);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .hint {
    flex: none;
    margin: 0;
    padding: 4px var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
    overflow: hidden;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hint.bad {
    color: var(--qm-danger);
  }

  .hint.good {
    color: var(--qm-ok);
  }

  .hint.set {
    color: var(--qm-warn);
  }
</style>
