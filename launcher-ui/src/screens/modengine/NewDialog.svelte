<script lang="ts">
  // What is new, and how it is made. Changing one of the game's things writes nothing yet: it opens
  // in the inspector, and the first value typed there makes its table.
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { call, errorText } from "../../lib/api";
  import { commands, type FieldEdit, type ThingKind } from "../../lib/bindings";
  import { factionPlace, listOf, listText, namedKind } from "../../lib/engine/inspect";
  import type { Field, Json, Obj } from "../../lib/engine/mapedit";
  import { EXAMPLES, idFrom, loaderFor, routeOf, starterFor } from "../../lib/engine/newthing";
  import { nameOf, pictureKey } from "../../lib/engine/keys";
  import { GAME_KIND, GROUPS, portraitOf, words, type Row } from "../../lib/engine/things";
  import { Button, Combo, Dialog, type ComboItem } from "../../components/ui";
  import { engine } from "../../lib/stores/engine.svelte";
  import { layout } from "../../lib/stores/layout.svelte";
  import { kindLabel, outline } from "../../lib/stores/outline.svelte";
  import { pictures } from "../../lib/stores/pictures.svelte";
  import { plugins } from "../../lib/stores/plugins.svelte";
  import { studio } from "../../lib/stores/studio.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import KindIcon from "./KindIcon.svelte";
  import Picture from "./Picture.svelte";
  import PicturePicker, { type PictureAsk } from "./PicturePicker.svelte";

  interface Props {
    open?: boolean;
    /** The kind it opens at; none lets the dialog keep its last. */
    kind: ThingKind | null;
    /** A new one like the thing picked in the Outline. */
    like?: boolean;
  }

  let { open = $bindable(false), kind: asked, like = false }: Props = $props();

  type How = "game" | "data" | "example" | "code";

  let kind = $state<ThingKind>("weapon");
  let how = $state<How>("data");
  let find = $state("");
  let id = $state("");
  /** The id was typed by hand: it no longer follows the name. */
  let ownId = $state(false);
  let values = $state<Obj>({});
  /** What the form was filled in with, before anything was typed. */
  let from: Obj = {};
  let picked = $state<string | null>(null);
  let example = $state<string | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  const uid = $props.id();

  /** What the mod's plugins make: each has a form of its own for it. */
  const theirs = $derived(plugins.on.flatMap((p) => p.kinds.filter((k) => k.new).map((k) => ({ key: `${p.id}:${k.id}`, plugin: p, kind: k }))));
  let theirKey = $state<string | null>(null);
  const their = $derived(theirs.find((x) => x.key === theirKey) ?? null);

  const faction = $derived(outline.data ? factionPlace(outline.data, null) : null);
  const route = $derived(routeOf(kind, faction));
  const mod = $derived(idFrom(engine.projects?.projects.find((p) => p.folder === engine.folder)?.id ?? engine.folder ?? "mod"));
  /** Some keys name another kind of thing by the table they are in. */
  const homeTable = $derived(({ explosion: "explosions", sound: "sound_lines" } as Partial<Record<ThingKind, string>>)[kind] ?? "");
  const mine = $derived(outline.mine.get(kind) ?? []);
  const game = $derived(GAME_KIND[kind] ? [...mine.filter((r) => r.replaces), ...outline.games(kind)] : []);
  const shown = $derived(game.filter((r) => `${r.label} ${r.id}`.toLowerCase().includes(find.trim().toLowerCase())));
  const examples = $derived((EXAMPLES[kind] ?? []).flatMap((x) => engine.templates.find((y) => y.id === x) ?? []));
  const chosenExample = $derived(example ?? examples[0]?.id ?? null);
  const tool = $derived(({ patch: "studio", structure: "structures", sprite: "sprites" } as const)[kind as "patch"] ?? null);
  const withCode = $derived(kind !== "patch" && kind !== "sprite" && kind !== "text" && kind !== "option");

  const ways = $derived.by(() => {
    const out: { how: How; label: string; text: string }[] = [];
    if (GAME_KIND[kind]) out.push({ how: "game", label: t("modengine.new.game"), text: t("modengine.new.game_text") });
    if (route || tool) out.push({ how: "data", label: kind === "vehicle" ? t("modengine.new.variant") : t("modengine.new.new"), text: route ? t("modengine.new.new_text", { file: route.file }) : t("modengine.new.tool_text") });
    if (examples.length > 0) out.push({ how: "example", label: t("modengine.new.example"), text: t("modengine.new.example_text") });
    if (withCode) out.push({ how: "code", label: t("modengine.new.code"), text: t("modengine.new.code_text") });
    return out;
  });
  const way = $derived(ways.some((w) => w.how === how) ? how : (ways[0]?.how ?? "code"));

  $effect(() => {
    if (!open) return;
    untrack(() => {
      if (like && asked) {
        choose(asked);
        how = "data";
      } else if (untouched) choose(asked ?? (outline.row && (GAME_KIND[outline.row.group] || routeOf(outline.row.group, faction)) ? outline.row.group : kind));
      else if (asked && asked !== kind) choose(asked);
      error = null;
      engine.loadTemplates().catch(() => {});
      void outline.readGame(kind);
      pictures.readGame();
    });
  });

  function choose(k: ThingKind) {
    kind = k;
    theirKey = null;
    find = id = "";
    ownId = false;
    values = {};
    picked = example = error = null;
    // What is picked in the Outline is what the new one most likely starts from.
    const r = outline.row;
    from = {};
    if (r?.group === k && r.id) for (const key of ["based_on", "of"]) if (routeOf(k, faction)?.fields.some((f) => f.key === key)) from[key] = r.replaces ?? r.id;
    values = { ...from };
    void outline.readGame(k);
  }

  $effect(() => {
    // The kinds its fields name, for their lists.
    for (const f of route?.fields ?? []) {
      const k = namedKind(f, homeTable);
      if (k) untrack(() => void outline.readGame(k));
    }
  });

  function offers(f: Field): { value: string; label: string }[] {
    const k = namedKind(f, homeTable);
    if (!k) return [];
    const rows = [...outline.everyOne(k).values()];
    return (f.kind === "enum" && k !== "weapon" ? rows.filter((r) => f.options?.includes(r.id)) : rows).map((r) => ({ value: r.id, label: r.label }));
  }

  const PICTURED = new Set<ThingKind>(["weapon", "vehicle", "soldier", "structure"]);
  const portrait = (r: Row | null) => (r ? portraitOf(r, engine.folder, (n) => pictures.game.get(n.toLowerCase())?.sprite) : null);

  let picking = $state<PictureAsk | null>(null);

  const value = (f: Field) => {
    const v = values[f.key] ?? route?.seed[f.key];
    return Array.isArray(v) ? listText(v.map(String)) : v === undefined || v === null ? "" : String(v);
  };

  function put(f: Field, text: string) {
    const s = text.trim();
    const v: Json | undefined = s === "" ? undefined : f.kind === "strings" || f.kind === "kinds" ? listOf(s) : (f.kind === "number" || f.kind === "integer" || f.key === "spacing" || f.key === "time") && Number.isFinite(Number(s)) ? Number(s) : s;
    const { [f.key]: _, ...kept } = values;
    values = v === undefined ? kept : { ...kept, [f.key]: v };
    if (/^(name|title|label)$/.test(f.key) && !ownId && kind !== "text") id = idFrom(s).slice(0, 40);
  }

  /** The name comes first: the id is made from it. */
  const lead = $derived((route?.fields ?? []).filter((f) => /^(name|title|label)$/.test(f.key)));
  const others = $derived((route?.fields ?? []).filter((f) => !lead.includes(f)));

  /** Nothing is typed or picked that a stray Escape would lose. */
  const untouched = $derived(id.trim() === "" && Object.entries(values).every(([k, v]) => from[k] === v) && !busy);

  const missing = $derived((route?.fields ?? []).filter((f) => (f.required || route?.need.includes(f.key)) && value(f) === ""));
  /** Numbers that were typed as something else. */
  const wrong = $derived((route?.fields ?? []).filter((f) => (f.kind === "number" || f.kind === "integer") && typeof values[f.key] === "string"));
  const idLabel = $derived(way === "code" ? t("modengine.file_tree.file_name") : kind === "text" ? t("modengine.new.text_from") : t("modengine.outline.id"));
  /** What Create still waits for, by its labels. */
  const lacks = $derived(their || tool || !(way === "code" || way === "data") ? [] : [...(id.trim() === "" && (way === "code" || route?.asksId) ? [idLabel] : []), ...(way === "data" ? missing.map((f) => nameOf(f.key, false)) : [])]);
  const taken = $derived(id.trim() !== "" && mine.some((r) => r.id === id.trim()));
  const ready = $derived(
    their ? true
    : way === "game" ? picked !== null
    : way === "example" ? chosenExample !== null
    : way === "code" ? idFrom(id) !== ""
    : tool ? true
    : route !== null && missing.length === 0 && wrong.length === 0 && !taken && (!route.asksId || id.trim() !== ""),
  );

  /** Up and down go along a list and pick as they go. */
  function along(e: KeyboardEvent & { currentTarget: HTMLElement }) {
    const by = ({ ArrowDown: 1, ArrowUp: -1 } as Record<string, number>)[e.key];
    if (!by) return;
    e.preventDefault();
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>("button")];
    const next = all[all.indexOf(document.activeElement as HTMLElement) + by];
    next?.focus();
    next?.click();
  }

  async function make() {
    if (!ready || busy) return;
    busy = true;
    error = null;
    try {
      if (their) plugins.show(their.plugin.id, { type: "new", kind: their.kind.id });
      else if (way === "game") {
        const r = game.find((x) => x.key === picked) as Row;
        layout.tab = "outline";
        layout.showRight = true;
        outline.pick(r);
        await outline.view(r);
      } else if (way === "example") {
        const x = examples.find((y) => y.id === chosenExample);
        open = false;
        if (x) await outline.watch(() => engine.addExample(x), kind);
      } else if (way === "code") await code();
      else if (tool) {
        engine.show(tool);
        if (tool === "studio" && engine.folder) {
          if (studio.folder !== engine.folder) await studio.load(engine.folder);
          if (!studio.dirty || (await engine.confirmLeave())) studio.newPatch("pattern");
        }
      } else await data();
      open = false;
      choose(kind);
    } catch (e) {
      error = errorText(e);
      // Said here when the dialog is there no more to say it.
      if (!open) toasts.error(error);
    } finally {
      busy = false;
    }
  }

  async function data() {
    const r = route;
    if (!r) return;
    const name = id.trim();
    const all = { ...r.seed, ...values };
    const first: FieldEdit[] = [...(r.idKey ? [{ key: [r.idKey], value: name }] : []), ...Object.entries(all).map(([k, v]) => ({ key: [k], value: v }))];
    const isText = kind === "text";
    await engine.setFields(
      r.file,
      async (text) => {
        if (isText) return { key: ["strings"], first: [] };
        const list = r.list ? await call(commands.engineFieldValues(text, r.list)) : [];
        const at = r.at(name, Array.isArray(list) ? list.length : 0);
        // A named table with nothing in it is still the thing.
        return { key: at, first };
      },
      isText ? [{ key: [name], value: all.to ?? "" }] : [],
    );
    await outline.read();
    const made = [...outline.mine.values()].flat().filter((x) => x.group === kind && x.things.some((y) => y.file === r.file));
    const row = made.find((x) => name !== "" && x.id === name) ?? made.at(-1);
    if (row) await outline.show(row);
  }

  async function code() {
    const name = idFrom(id);
    const file = `${name}.lua`;
    const folder = engine.folder;
    if (!folder) return;
    if (engine.tree.some((e) => e.path.toLowerCase() === file)) throw new Error(t("modengine.new.file_there", { file }));
    await engine.create(file, false);
    await engine.put([{ path: file, text: starterFor(kind, name, mod) }]);
    for (const entry of loaderFor(file, name, mod)) {
      await engine.setFields(
        "qm.toml",
        async (text) => {
          const list = await call(commands.engineFieldValues(text, ["patches"]));
          return { key: ["patches", Array.isArray(list) ? list.length : 0], first: [] };
        },
        Object.entries(entry).map(([k, v]) => ({ key: [k], value: v })),
      );
    }
    await engine.open(file);
  }
</script>

{#snippet ask(f: Field)}
  {@const list = offers(f)}
  <label>
    <span>{nameOf(f.key, false)}</span>
    {#if f.kind === "enum" && list.length === 0}
      <select class="field" value={value(f)} onchange={(e) => put(f, e.currentTarget.value)}>
        <option value=""></option>
        {#each f.options ?? [] as o (o)}<option value={o}>{words(o)}</option>{/each}
      </select>
    {:else if list.length > 0}
      {@const k = namedKind(f, homeTable)}
      {#snippet mark(i: ComboItem)}<Picture of={k ? portrait(outline.any(k, i.value)) : null} lazy />{/snippet}
      <span class="combo">
        {#if k && PICTURED.has(k)}<span class="pic"><Picture of={portrait(outline.any(k, value(f)))} /></span>{/if}
        <Combo label={nameOf(f.key, false)} value={value(f)} items={list} many={f.kind === "strings" || f.kind === "kinds"} mark={k && PICTURED.has(k) ? mark : undefined} onchange={(s) => put(f, s)} />
      </span>
    {:else if pictureKey(f)}
      <span class="combo">
        <input type="text" value={value(f)} oninput={(e) => put(f, e.currentTarget.value)} />
        <Button onclick={() => (picking = { now: value(f), game: pictureKey(f)?.game ?? false, onpick: (s) => put(f, s) })}>{t("modengine.pictures.pick")}</Button>
      </span>
    {:else}
      <input class="field" type="text" data-autofocus={asked !== null && f === lead[0] ? "" : undefined} value={value(f)} oninput={(e) => put(f, e.currentTarget.value)} />
    {/if}
    {#if wrong.includes(f)}<small class="bad">{t("modengine.new.not_a_number")}</small>{/if}
    {#if f.help}<small class="help">{f.help}</small>{/if}
  </label>
{/snippet}

<Dialog bind:open title={t("modengine.frame.new")} size="xl" explicitClose={!untouched}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="new" onkeydown={(e) => e.key === "Enter" && !e.defaultPrevented && (e.target as Element).matches("input") && void make()}>
    <div class="kinds" role="listbox" tabindex="-1" aria-label={t("modengine.new.what")} onkeydown={(e) => along(e)}>
      {#each GROUPS.map((g) => g[0]).filter((k) => k !== "mod" && k !== "standard_issue") as k (k)}
        <button type="button" role="option" aria-selected={k === kind && !their} tabindex={k === kind && !their ? 0 : -1} data-autofocus={k === kind && asked === null ? "" : undefined} onclick={() => choose(k)}><KindIcon kind={k} /><span>{kindLabel(k)}</span></button>
      {/each}
      {#each theirs as x (x.key)}
        <button type="button" role="option" aria-selected={x === their} onclick={() => (theirKey = x.key)}><KindIcon kind="plugin" /><span>{x.kind.name}</span></button>
      {/each}
    </div>
    <div class="how">
      {#if their}
        <p class="about"><b>{their.plugin.name}</b>{their.kind.about}</p>
      {:else}
        <div class="ways" role="radiogroup" aria-label={t("modengine.new.how")}>
          {#each ways as w (w.how)}
            <label class={{ on: w.how === way }}>
              <input type="radio" name="{uid}-how" checked={w.how === way} onchange={() => ((how = w.how), (error = null))} />
              <span><b>{w.label}</b><small>{w.text}</small></span>
            </label>
          {/each}
        </div>
        <div class="form">
          {#if way === "game"}
            <input class="field" type="search" data-autofocus={asked === null ? undefined : ""} placeholder={t("modengine.outline.filter")} aria-label={t("modengine.outline.filter")} bind:value={() => find, (v) => ((find = v), (picked = v.trim() ? (shown[0]?.key ?? null) : null))} />
            <div class="list" role="listbox" tabindex="-1" aria-label={t("modengine.new.which")} onkeydown={(e) => along(e)}>
              {#each shown as r, i (r.key)}
                <button type="button" role="option" aria-selected={picked === r.key} tabindex={picked === r.key || (i === 0 && picked === null) ? 0 : -1} onclick={() => (picked = r.key)} ondblclick={() => void make()}>
                  {#if PICTURED.has(kind)}<span class="pic"><Picture of={portrait(r)} lazy /></span>{/if}
                  <span>{r.label}</span>
                  <small>{r.replaces ? t("modengine.new.changed_already") : r.id}</small>
                </button>
              {:else}
                <p>{outline.game[GAME_KIND[kind] ?? kind] ? t("modengine.outline.nothing_found") : t("modengine.inspector.reading")}</p>
              {/each}
            </div>
          {:else if way === "example"}
            <div class="list" role="listbox" tabindex="-1" aria-label={t("modengine.new.which")} onkeydown={(e) => along(e)}>
              {#each examples as x (x.id)}
                <button type="button" role="option" class="tall" aria-selected={chosenExample === x.id} tabindex={chosenExample === x.id ? 0 : -1} onclick={() => (example = x.id)} ondblclick={() => void make()}>
                  <span>{x.name}</span>
                  <small>{x.summary}</small>
                </button>
              {/each}
            </div>
          {:else if way === "code" || (route && !tool)}
            <div class="fields">
              {#if way === "data"}{#each lead as f (f.key)}{@render ask(f)}{/each}{/if}
              {#if way === "code" || route?.asksId}
                <label>
                  <span>{idLabel}</span>
                  <input class="field" type="text" spellcheck="false" data-autofocus={asked === null || lead.length > 0 ? undefined : ""} bind:value={id} oninput={() => (ownId = id !== "")} />
                  {#if taken && way !== "code"}<small class="bad">{t("modengine.new.taken")}</small>{:else if way === "code" && idFrom(id)}<small>{idFrom(id)}.lua</small>{/if}
                </label>
              {/if}
              {#if way === "data"}
                {#each others as f (f.key)}{@render ask(f)}{/each}
              {/if}
            </div>
          {/if}
        </div>
      {/if}
      {#if error}<p class="bad" role="alert">{error}</p>{/if}
    </div>
  </div>
  {#snippet footer()}
    {#if lacks.length > 0}<small class="lacks">{t("modengine.new.lacks", { fields: lacks.join(", ") })}</small>{/if}
    <Button variant="ghost" onclick={() => (open = false)}>{t("common.cancel")}</Button>
    <Button variant="primary" disabled={!ready || busy} aria-busy={busy} onclick={make}>{their || way === "game" || (way === "data" && tool) ? t("common.open") : t("common.create")}</Button>
  {/snippet}
</Dialog>
<PicturePicker bind:ask={picking} />

<style>
  .new {
    display: grid;
    flex: 1;
    grid-template-columns: minmax(11em, 15em) minmax(0, 1fr);
    gap: var(--qm-space-4);
    min-height: 0;
    height: 100%;
  }

  .kinds,
  .list {
    position: relative;
    min-height: 0;
    overflow: auto;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
  }

  .kinds button,
  .list button {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    width: 100%;
    min-height: var(--qm-row-h);
    padding: 2px var(--qm-space-3);
    border: 0;
    background: none;
    font-size: var(--qm-text-13);
    text-align: left;
  }

  .list button {
    justify-content: space-between;
    border-bottom: 1px solid var(--qm-border);
  }

  .pic {
    flex: none;
    width: 4em;
    height: 2.2em;
  }

  .list button > span:not(.pic) {
    flex: 1;
  }

  .combo {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .combo > :global(input) {
    flex: 1;
    min-width: 0;
    height: var(--qm-row-h);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
  }

  .list .tall {
    flex-direction: column;
    align-items: flex-start;
    gap: 0;
    padding-block: var(--qm-space-2);
  }

  :is(.kinds, .list) button:hover {
    background: var(--qm-hover);
  }

  :is(.kinds, .list) button[aria-selected="true"] {
    background: var(--qm-raised);
  }

  :is(.kinds, .list) button:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  .kinds :global(.qm-icon) {
    flex: none;
  }

  small {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }

  .how {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
    min-width: 0;
    min-height: 0;
  }

  .ways {
    display: grid;
    flex: none;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, max(15em, 34%)), 1fr));
    gap: var(--qm-space-2);
  }

  .ways label {
    display: flex;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2) var(--qm-space-3);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    cursor: pointer;
  }

  .ways label.on {
    border-color: var(--qm-text);
    background: var(--qm-raised);
  }

  .ways input {
    flex: none;
    align-self: start;
    margin: 3px 0 0;
    accent-color: var(--qm-text);
  }

  .ways span {
    display: grid;
    align-content: start;
  }

  .ways b {
    font-weight: 600;
  }

  .about {
    display: grid;
    gap: var(--qm-space-1);
    margin: 0;
    padding: var(--qm-space-3);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
  }

  .form {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-height: 0;
  }

  .list {
    flex: 1;
  }

  .list p {
    margin: 0;
    padding: var(--qm-space-3);
    color: var(--qm-text-muted);
  }

  .fields {
    position: relative;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 20em), 1fr));
    align-content: start;
    gap: var(--qm-space-3) var(--qm-space-4);
    min-height: 0;
    overflow: auto;
    padding: 2px;
  }

  .fields label {
    display: grid;
    align-content: start;
    gap: 2px;
  }

  .field {
    min-width: 0;
    height: var(--qm-row-h);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
  }

  .help {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }

  .lacks {
    margin-inline-end: auto;
  }

  .bad {
    margin: 0;
    color: var(--qm-danger);
  }
</style>
