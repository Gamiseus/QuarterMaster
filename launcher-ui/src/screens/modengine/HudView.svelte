<script lang="ts">
  // The battle's screen: the mod's rows of buttons where the game will draw them, moved by dragging
  // or with the arrow keys, and the game's own pieces to hide. Every change goes into the file as a
  // step that can be taken back.
  import { t } from "../../lib/i18n.svelte";
  import { call } from "../../lib/api";
  import { commands, type FieldEdit, type KeyStep, type SpriteRef } from "../../lib/bindings";
  import { Button, EmptyState, IconButton, Select } from "../../components/ui";
  import { IconChevronDown, IconPlus, IconTrash } from "../../components/icons";
  import { buttonsOf, CLASSIC, lay, PIECES, rowOf, rowOfMenu, sizeFrom, snapRow, type Align, type HudButton } from "../../lib/engine/hud";
  import { isObj, setAt, unsetAt, type Json, type Obj } from "../../lib/engine/mapedit";
  import { idFrom } from "../../lib/engine/newthing";
  import { words } from "../../lib/engine/things";
  import { dock } from "../../lib/stores/dock.svelte";
  import { engine } from "../../lib/stores/engine.svelte";
  import { outline } from "../../lib/stores/outline.svelte";
  import { pictures } from "../../lib/stores/pictures.svelte";
  import Dock from "./Dock.svelte";
  import PanelSection from "./PanelSection.svelte";
  import Picture from "./Picture.svelte";
  import PicturePicker, { type PictureAsk } from "./PicturePicker.svelte";
  import ToolHelp from "./ToolHelp.svelte";

  let { folder }: { folder: string } = $props();

  let doc = $state.raw<Obj | null>(null);
  let abilities = $state.raw<Obj>({});
  let screen = $state<"campaign" | "classic">("campaign");
  let menu = $state("");
  let picked = $state("main");
  let drag = $state<{ row: string; from: { x: number; y: number }; start: { x: number; y: number }; to: { x: number; y: number } | null; button: number | null; on?: { x: number | null; y: number | null } } | null>(null);
  /** Where the arrow keys have moved a row, until they rest: then it is one step. */
  let nudged = $state<{ row: string; x: number; y: number } | null>(null);
  let resting = 0;
  let picking = $state<PictureAsk | null>(null);
  let stage = $state<SVGSVGElement | null>(null);
  let room = $state({ w: 1280, h: 720 });
  /** How many of the screen's pixels one of the window's is: words stay as large as elsewhere. */
  const unit = $derived(1 / Math.max(0.1, Math.min(room.w / 1280, room.h / 720)));

  /** The file that has [hud]; a mod without one gets it in its qm.toml. */
  const file = $derived((outline.mine.get("hud") ?? []).flatMap((r) => r.things).find((x) => x.file.endsWith(".toml"))?.file ?? "qm.toml");

  let seq = 0;
  $effect(() => {
    void outline.rev;
    const from = file;
    const n = ++seq;
    void engine
      .peek(from)
      .then(async (text) => (text === null ? {} : ((await call(commands.engineFieldValues(text, []), { expect: ["invalid_input"] })) as Json)))
      // A file in the middle of being typed keeps what it showed.
      .then((got) => {
        if (n !== seq) return;
        const all = isObj(got) ? got : {};
        doc = isObj(all.hud) ? all.hud : {};
        abilities = isObj(all.abilities) ? all.abilities : {};
      }, () => {});
  });
  $effect(() => pictures.readGame());

  const hidden = $derived(new Set(Array.isArray(doc?.hide) ? doc.hide.map(String) : []));
  const all = $derived(buttonsOf(doc ?? {}));
  const tables = $derived(isObj(doc?.rows) ? doc.rows : {});
  const menus = $derived([...new Set(all.flatMap((b) => (b.menu ? [b.menu] : [])))]);
  /** The game's own bar at the bottom right moves the default place up. */
  const bar = $derived(screen === "classic" || !hidden.has("abilities"));
  const names = $derived([...new Set(["main", ...Object.keys(tables), ...all.filter((b) => !b.menu).map((b) => b.row)])]);
  const rows = $derived(
    names.map((id) => {
      const own = rowOf(id, tables[id], bar);
      const to = drag?.row === id && drag.to ? drag.to : nudged?.row === id ? nudged : null;
      const row = to ? { ...own, x: to.x, y: to.y } : own;
      const open = menu !== "" && rowOfMenu(menu, all) === id;
      const buttons = all.filter((b) => (open ? b.menu === menu : !b.menu && b.row === id));
      return { row, buttons, open, boxes: lay(row, buttons.length + (open ? 1 : 0)) };
    }),
  );
  const now = $derived(rows.find((r) => r.row.id === picked) ?? rows[0]);

  /** What a button leaves out is its ability's. */
  const said = (b: HudButton, key: string): string => {
    const own = b.doc[key];
    const from = typeof b.doc.ability === "string" ? abilities[b.doc.ability] : undefined;
    const theirs = isObj(from) ? from[key] : undefined;
    return typeof own === "string" ? own : typeof theirs === "string" ? theirs : "";
  };
  const iconOf = (b: HudButton): SpriteRef | null => {
    const name = said(b, "icon");
    if (!name) return null;
    return engine.tree.some((e) => e.path === name) ? { source: "workspace", owner: folder, path: name } : (pictures.game.get(name.toLowerCase())?.sprite ?? null);
  };
  const labelOf = (b: HudButton) => said(b, "label") || said(b, "name") || b.id;

  function write(key: KeyStep[], edits: FieldEdit[]) {
    // The next edit builds on this one, which the file has a moment later.
    seq++;
    doc = edits.reduce((d, e) => (e.value === null ? unsetAt(d, [...key, ...e.key], 0) : setAt(d, [...key, ...e.key], e.value as Json)), doc ?? {});
    void engine.setFields(file, async () => ({ key: ["hud", ...key], first: [] }), edits).catch(() => {});
  }
  const setRow = (id: string, edits: FieldEdit[]) => write(["rows", id], edits);

  function hide(piece: string, on: boolean) {
    const next = on ? [...hidden, piece] : [...hidden].filter((p) => p !== piece);
    write([], [{ key: ["hide"], value: next.length > 0 ? next : null }]);
  }

  /** One place earlier or later in its row: every button there gets its number. */
  function move(b: HudButton, by: -1 | 1) {
    const list = [...(now?.buttons ?? [])];
    const i = list.indexOf(b);
    if (i < 0 || !list[i + by]) return;
    [list[i], list[i + by]] = [list[i + by], list[i]];
    write([], list.map((x, n) => ({ key: ["buttons", x.at, "order"], value: n + 1 })));
  }

  function addButton() {
    const taken = new Set(all.map((b) => b.id));
    let n = all.length + 1;
    while (taken.has(`button_${n}`)) n++;
    // One without a number goes before those that have one.
    const last = Math.max(0, ...(now?.buttons ?? []).map((b) => b.order));
    write(["buttons", all.length], [
      { key: ["id"], value: `button_${n}` },
      { key: ["label"], value: `${n}` },
      ...(now && now.row.id !== "main" ? [{ key: ["row"], value: now.row.id }] : []),
      ...(last > 0 ? [{ key: ["order"], value: last + 1 }] : []),
    ]);
  }

  function removeButton(b: HudButton) {
    write([], [{ key: ["buttons", b.at], value: null }]);
    if (!menus.includes(menu)) menu = "";
  }

  /** Takes a row's place out; its buttons are shown in the main one. */
  function removeRow(id: string) {
    write([], [{ key: ["rows", id], value: null }, ...all.filter((b) => b.row === id).map((b) => ({ key: ["buttons", b.at, "row"], value: null }))]);
    picked = "main";
  }

  function pickIcon(b: HudButton) {
    picking = { now: said(b, "icon"), game: true, onpick: (value) => write(["buttons", b.at], [{ key: ["icon"], value }]) };
  }

  function addRow() {
    const taken = new Set(names);
    let n = 1;
    while (taken.has(idFrom(`row ${n}`))) n++;
    picked = idFrom(`row ${n}`);
    setRow(picked, [{ key: ["x"], value: 640 }, { key: ["y"], value: 120 }, { key: ["align"], value: "center" }]);
  }

  /** Where on the game's screen the pointer is. */
  function at(e: PointerEvent): { x: number; y: number } {
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(stage?.getScreenCTM()?.inverse());
    return { x: p.x, y: p.y };
  }

  /** `button`: it began on a button, so a press without a drag shows the button's values. */
  function down(e: PointerEvent, id: string) {
    if (e.button !== 0) return;
    rest();
    const r = rows.find((x) => x.row.id === id);
    if (!r) return;
    const on = e.target instanceof Element ? e.target.closest<SVGElement>(".hudbutton")?.dataset.at : undefined;
    const button = on === undefined ? null : Number(on);
    picked = id;
    drag = { row: id, from: at(e), start: { x: r.row.x, y: r.row.y }, to: null, button };
    stage?.setPointerCapture(e.pointerId);
    stage?.focus();
    e.preventDefault();
  }

  const within = (v: number, most: number) => Math.max(0, Math.min(most, Math.round(v)));

  function onpointermove(e: PointerEvent) {
    if (!drag) return;
    const p = at(e);
    const [dx, dy] = [p.x - drag.from.x, p.y - drag.from.y];
    if (!drag.to && Math.hypot(dx, dy) < 3) return;
    const [x, y] = [drag.start.x + dx, drag.start.y + dy];
    const it = rows.find((r) => r.row.id === drag?.row);
    const to = e.altKey || !it ? { x, y, on: undefined } : snapRow({ ...it.row, x, y }, it.boxes.length, rows.filter((r) => r !== it).map((r) => r.boxes), 6 * unit);
    drag = { ...drag, to: { x: within(to.x, 1280), y: within(to.y, 720) }, on: to.on };
  }

  function onpointerup() {
    const d = drag;
    if (d?.to) setRow(d.row, [{ key: ["x"], value: d.to.x }, { key: ["y"], value: d.to.y }]);
    else if (d && d.button !== null) values(d.button);
    drag = null;
  }

  /** The arrow keys are done: the row's new place goes into the file. */
  function rest() {
    clearTimeout(resting);
    const n = nudged;
    nudged = null;
    if (n) setRow(n.row, [{ key: ["x"], value: n.x }, { key: ["y"], value: n.y }]);
  }
  $effect(() => () => clearTimeout(resting));

  function onkeydown(e: KeyboardEvent) {
    const by = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
    if (e.key === "Escape" && drag) drag = null;
    else if (by && now) {
      const step = e.shiftKey ? 10 : 1;
      nudged = { row: now.row.id, x: within(now.row.x + by[0] * step, 1280), y: within(now.row.y + by[1] * step, 720) };
      clearTimeout(resting);
      resting = window.setTimeout(rest, 600);
    } else {
      if (e.key !== "Shift") rest();
      return;
    }
    e.preventDefault();
  }

  function number(e: Event, id: string, key: string) {
    const field = e.currentTarget as HTMLInputElement;
    const v = field.value.trim();
    const n = key === "size" ? sizeFrom(v) : Number(v.replace(",", "."));
    if (v === "" || (n !== null && (typeof n !== "number" || Number.isFinite(n)))) setRow(id, [{ key: [key], value: v === "" ? null : n }]);
    // As the file has it now, also when what was typed is no number.
    field.value = set(id, key);
  }
  /** Everything else of a button is in the Inspector, open at the button. */
  function values(at: number) {
    const row = (outline.mine.get("hud") ?? [])[0];
    if (!row) return;
    outline.pick(row);
    outline.unfold = { list: "buttons", at };
    dock.front["hud:"] = "inspector";
  }

  /** What stands in the file for a row's key; nothing when the loader's default holds. */
  const set = (id: string, key: string): string => {
    const r = tables[id];
    const v = isObj(r) ? r[key] : undefined;
    return typeof v === "number" ? String(v) : Array.isArray(v) ? v.join(", ") : "";
  };
</script>

<Dock tabs={doc ? [{ id: "hud", label: t("modengine.hud.layout"), content: panel }] : []} />

{#snippet panel()}
  <div class="qm-panel-body">
    <PanelSection id="hud.rows" title={t("modengine.hud.rows")}>
      {#snippet actions()}<Button size="sm" variant="ghost" onclick={addRow}><IconPlus /> {t("modengine.hud.new_row")}</Button>{/snippet}
      <div class="which">
        <Select label={t("modengine.hud.row")} items={names.map((n) => ({ value: n, label: words(n) }))} bind:value={picked} />
        {#if now && now.row.id !== "main"}<IconButton icon={IconTrash} label={t("modengine.hud.delete_row")} onclick={() => removeRow(now.row.id)} />{/if}
      </div>
      {#if now}
        {@const r = now.row}
        <div class="grid">
          {#each [["x", r.x], ["y", r.y], ["width", r.width], ["gap", r.gap]] as [string, number][] as [key, value] (key)}
            <label><span>{t(`modengine.hud.${key as "x" | "y" | "width" | "gap"}`)}</span><input class="qm-field" type="text" inputmode="numeric" value={set(r.id, key)} placeholder={String(value)} onchange={(e) => number(e, r.id, key)} /></label>
          {/each}
          <label><span>{t("modengine.hud.size")}</span><input class="qm-field" type="text" inputmode="numeric" value={set(r.id, "size")} placeholder={String(r.size[0])} onchange={(e) => number(e, r.id, "size")} /></label>
          <Select label={t("modengine.hud.align")} items={(["right", "center", "left"] as Align[]).map((a) => ({ value: a, label: t(`modengine.hud.${a}`) }))} bind:value={() => r.align, (v) => setRow(r.id, [{ key: ["align"], value: v }])} />
        </div>
      {/if}
    </PanelSection>
    <PanelSection id="hud.buttons" title={now?.open ? t("modengine.hud.in_menu", { menu: words(menu) }) : t("modengine.hud.buttons")}>
      {#snippet actions()}{#if !now?.open}<Button size="sm" variant="ghost" onclick={addButton}><IconPlus /> {t("modengine.hud.new_button")}</Button>{/if}{/snippet}
      {#each now?.buttons ?? [] as b, i (b.at)}
        <div class="button">
          <button type="button" class="pic" title={t("modengine.pictures.pick")} aria-label={`${labelOf(b)}: ${t("modengine.pictures.pick")}`} onclick={() => pickIcon(b)}><Picture of={iconOf(b)} /></button>
          <button type="button" class="name" title={b.id} onclick={() => values(b.at)}>{labelOf(b)}</button>
          {#if b.opens}<Button size="sm" variant="ghost" onclick={() => (menu = b.opens)}>{t("modengine.hud.opens", { menu: words(b.opens) })}</Button>{/if}
          <span class="up"><IconButton icon={IconChevronDown} label={t("modengine.hud.earlier")} disabled={i === 0} onclick={() => move(b, -1)} /></span>
          <IconButton icon={IconChevronDown} label={t("modengine.hud.later")} disabled={i === (now?.buttons.length ?? 0) - 1} onclick={() => move(b, 1)} />
          <IconButton icon={IconTrash} label={t("modengine.hud.delete_button")} onclick={() => removeButton(b)} />
        </div>
      {:else}
        <p class="qm-muted">{t("modengine.hud.no_buttons")}</p>
      {/each}
    </PanelSection>
    <PanelSection id="hud.pieces" title={t("modengine.hud.pieces")}>
      {#each PIECES as p (p.id)}
        <label class="check"><input type="checkbox" class="qm-check" checked={!hidden.has(p.id)} onchange={(e) => hide(p.id, !e.currentTarget.checked)} /> {t(`modengine.hud.piece.${p.id}` as Parameters<typeof t>[0])}</label>
      {/each}
    </PanelSection>
  </div>
{/snippet}

<section class="qm-tool" aria-label={t("modengine.hud.hud")}>
  <div class="qm-tool-bar" role="toolbar" aria-label={t("modengine.hud.hud")}>
    <div class="qm-segments" role="group" aria-label={t("common.show")}>
      <button type="button" aria-pressed={screen === "campaign"} onclick={() => (screen = "campaign")}>{t("modengine.live.campaign")}</button>
      <button type="button" aria-pressed={screen === "classic"} onclick={() => (screen = "classic")}>{t("modengine.live.classic")}</button>
    </div>
    {#if menus.length > 0}
      <div class="menus"><Select label={t("modengine.hud.menu")} hideLabel items={[{ value: "", label: t("modengine.hud.no_menu") }, ...menus.map((m) => ({ value: m, label: t("modengine.hud.in_menu", { menu: words(m) }) }))]} bind:value={menu} /></div>
    {/if}
  </div>
  {#if doc && all.length === 0 && Object.keys(tables).length === 0 && hidden.size === 0}
    <div class="first">
      <EmptyState title={t("modengine.hud.empty")} body={t("modengine.hud.empty_text")}>
        {#snippet action()}<Button size="sm" variant="primary" onclick={addButton}>{t("modengine.hud.new_button")}</Button>{/snippet}
      </EmptyState>
    </div>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="holds" bind:clientWidth={() => room.w, (w) => (room.w = w)} bind:clientHeight={() => room.h, (h) => (room.h = h)}>
  <svg class="stage" viewBox="0 0 1280 720" style:--unit={unit} role="group" tabindex="0" aria-label={t("modengine.hud.screen")} bind:this={stage} {onpointermove} {onpointerup} onpointercancel={() => (drag = null)} {onkeydown} onblur={rest}>
    <rect class="screen" width="1280" height="720" />
    {#each PIECES as p (p.id)}
      {#if p.box && !hidden.has(p.id) && (screen === "campaign" || p.id === "minimap")}
        <g class="game"><rect x={p.box.x} y={p.box.y} width={p.box.w} height={p.box.h} /><text x={p.box.x > 640 ? p.box.x + p.box.w - 6 : p.box.x + 6} y={p.box.y + 14 * unit} text-anchor={p.box.x > 640 ? "end" : "start"}>{t(`modengine.hud.piece.${p.id}` as Parameters<typeof t>[0])}</text></g>
      {/if}
    {/each}
    {#if screen === "classic"}<g class="game"><rect x={CLASSIC.x} y={CLASSIC.y} width={CLASSIC.w} height={CLASSIC.h} /><text x={CLASSIC.x + 6} y={CLASSIC.y + 14 * unit}>{t("modengine.hud.classics")}</text></g>{/if}
    {#each rows as { row, buttons, boxes, open } (row.id)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <g class={["row", { on: row.id === now?.row.id }]} onpointerdown={(e) => down(e, row.id)}>
        {#each boxes as b, i (i)}
          {@const it = buttons[i]}
          {@const of = it ? iconOf(it) : null}
          {@const url = of ? pictures.url(of) : undefined}
          <g class={{ hudbutton: it !== undefined }} data-at={it?.at}>
            <title>{it ? labelOf(it) : t("modengine.hud.back")}</title>
            <rect x={b.x} y={b.y} width={b.w} height={b.h} />
            {#if url}<image href={url} x={b.x + 3} y={b.y + 3} width={Math.max(0, b.w - 6)} height={Math.max(0, b.h - 6)} />
            {:else}<text x={b.x + b.w / 2} y={b.y + b.h / 2 + 4 * unit} text-anchor="middle">{(it ? labelOf(it) : open ? t("modengine.hud.back") : "").slice(0, Math.max(3, Math.floor(b.w / (7 * unit))))}</text>{/if}
          </g>
        {/each}
        <!-- Where its x and y are. -->
        <path class="anchor" d={`M${row.x - 9} ${row.y}h18M${row.x} ${row.y - 9}v18`} />
        <rect class="grip" x={row.x - 11} y={row.y - 11} width="22" height="22" />
        {#if row.id === now?.row.id}<text class="name" x={row.x > 1000 ? 1270 : row.x + 14} text-anchor={row.x > 1000 ? "end" : "start"} y={Math.max(14 * unit, row.y - 10)}>{words(row.id)} {row.x}, {row.y}</text>{/if}
      </g>
    {/each}
    {#if drag?.on}
      <path class="guide" d={`${drag.on.x === null ? "" : `M${drag.on.x} 0V720`}${drag.on.y === null ? "" : `M0 ${drag.on.y}H1280`}`} />
    {/if}
  </svg>
  </div>
  <!-- Read only when one is shown. -->
  <div hidden>{#each all as b (b.at)}<Picture of={iconOf(b)} />{/each}</div>
  <ToolHelp text={`${t("modengine.hud.how")} ${t("modengine.hud.how_snaps")}`} />
</section>

<PicturePicker bind:ask={picking} />

<style>
  .menus {
    min-width: 10em;
  }

  .holds {
    position: relative;
    flex: 1;
    min-height: 0;
    margin: var(--qm-space-2);
  }

  .stage {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    outline: none;
    touch-action: none;
    user-select: none;
  }

  .stage:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  .first {
    flex: none;
  }

  .screen {
    fill: var(--qm-canvas);
    stroke: var(--qm-border-strong);
  }

  .game rect {
    fill: color-mix(in srgb, var(--qm-text-muted) 10%, transparent);
    stroke: var(--qm-text-muted);
    stroke-dasharray: 5 4;
  }

  text {
    fill: var(--qm-text);
    font-size: calc(var(--qm-text-12) * var(--unit));
  }

  .game text {
    fill: var(--qm-text-muted);
  }

  .row {
    cursor: move;
  }

  .row rect {
    fill: var(--qm-raised);
    stroke: var(--qm-border-strong);
  }

  .row.on rect {
    stroke: var(--qm-accent);
    stroke-width: 2;
  }

  .row .grip {
    fill: transparent;
    stroke: none;
  }

  .anchor {
    stroke: var(--qm-accent);
    stroke-width: 2;
  }

  .row .name {
    fill: var(--qm-accent-text);
  }

  .guide {
    stroke: var(--qm-accent);
    stroke-dasharray: 4 4;
    pointer-events: none;
  }

  .which {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: end;
    gap: var(--qm-space-1);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(7em, 1fr));
    gap: var(--qm-space-2);
  }

  .grid label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .grid input {
    min-width: 0;
  }

  .button {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .pic {
    flex: none;
    width: 26px;
    height: 26px;
    padding: 1px;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
  }

  .pic:hover {
    border-color: var(--qm-edge);
  }

  .button .name {
    flex: 1;
    min-width: 4em;
    padding: 0;
    overflow: hidden;
    border: 0;
    background: none;
    color: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .up {
    display: inline-flex;
    transform: rotate(180deg);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    min-height: calc(var(--qm-row-h) - 4px);
  }
</style>
