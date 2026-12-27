<script lang="ts">
  // One table of the picked thing: its keys, the game's values and the mod's.
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { call } from "../../lib/api";
  import { commands, type FieldEdit, type GameValue, type KeyStep, type ThingKind } from "../../lib/bindings";
  import { setEditDoc } from "../../lib/engine/editdoc";
  import { fieldEdits, isSimple, left, namedKind, nudged, numberEdits, numberText, percentOf, placeOf, show, split, type NumberRow, type Part } from "../../lib/engine/inspect";
  import { offersFor, readOffers } from "../../lib/engine/offers";
  import { aboutOf, gameText, nameOf, pictureKey, sortNumbers, sortRest, soundKey } from "../../lib/engine/keys";
  import { getAt, labelOf, setAt, unsetAt, type Field, type Json, type Obj, type Path } from "../../lib/engine/mapedit";
  import { portraitOf, words } from "../../lib/engine/things";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import { engine } from "../../lib/stores/engine.svelte";
  import { outline } from "../../lib/stores/outline.svelte";
  import { pictures } from "../../lib/stores/pictures.svelte";
  import { IconChevronDown, IconChevronRight, IconReset } from "../../components/icons";
  import { Combo, IconButton, pickAll, type ComboItem, type MenuItem } from "../../components/ui";
  import SchemaField from "./maps/SchemaField.svelte";
  import Picture from "./Picture.svelte";
  import type { PictureAsk } from "./PicturePicker.svelte";
  import SoundButton from "./SoundButton.svelte";

  interface Props {
    part: Part;
    /** The same table of another thing, whose values stand in the place of the game's. */
    other?: { part: Part; name: string } | null;
    search: string;
    changedOnly: boolean;
    onhint: (hint: { key: string; help: string } | null) => void;
    /** Opens a row's menu at the pointer. */
    onmenu: (at: DOMRect, items: MenuItem[]) => void;
    /** Opens the picture picker. */
    onpicture: (ask: PictureAsk) => void;
  }

  let { part, other: beside = null, search, changedOnly, onhint, onmenu, onpicture }: Props = $props();

  let doc = $state.raw<Obj>({});
  /** The first text read: until then nothing says "not set". */
  let ready = $state(false);
  let open = $state<Record<string, boolean>>({});
  let folded = $state(false);
  $effect(() => {
    const u = outline.unfold;
    if (!u) return;
    folded = false;
    open = { ...untrack(() => open), [u.list]: true };
  });
  /** The file has a mistake: its values are shown as they were, and wait. */
  const broken = $derived(outline.data?.unread.includes(part.file) ?? false);
  /** Numbers typed that can't be read, by row. */
  let bad = $state<Record<string, string>>({});

  const valuesIn = (text: string, key: KeyStep[]): Promise<Json> => call(commands.engineFieldValues(text, key), { expect: ["invalid_input"] }) as Promise<Json>;

  async function read(p: Part): Promise<Obj> {
    const text = p.taken ? null : await engine.peek(p.file);
    if (text === null) return {};
    if (p.file === "mod.json") return JSON.parse(text) as Obj;
    const at = await placeOf(p, (key) => valuesIn(text, key));
    const got = at.first.length > 0 ? null : await valuesIn(text, at.key);
    return got !== null && typeof got === "object" && !Array.isArray(got) ? got : {};
  }

  let seq = 0;
  $effect(() => {
    void outline.rev;
    const p = part;
    const n = ++seq;
    read(p)
      .then((d) => {
        if (n !== seq) return;
        // Changed elsewhere: what could not be read is not what stands there now.
        if (Object.keys(bad).length > 0 && JSON.stringify(d) !== JSON.stringify(doc)) bad = {};
        doc = d;
      })
      .catch(() => {})
      .finally(() => n === seq && (ready = true));
  });

  function write(edits: FieldEdit[]) {
    const p = untrack(() => part);
    seq++;
    const mine = new Set(edits.flatMap((e) => [e.key.join("."), String(e.key.at(-1))]));
    if (Object.keys(bad).some((k) => mine.has(k))) bad = Object.fromEntries(Object.entries(bad).filter(([k]) => !mine.has(k)));
    // Shown at once; the file's own answer follows.
    doc = edits.reduce((d, e) => (e.value === null ? unsetAt(d, e.key, 0) : setAt(d, e.key, e.value as Json)), doc);
    engine
      .setFields(p.file, async (text) => placeOf(p, (key) => valuesIn(text, key)), edits)
      // Its line comes into view, when its file is in front.
      .then(async () => {
        const set = edits.find((e) => e.value !== null);
        if (set && engine.view === "files" && engine.active === p.file) await toLine(set.key, true);
      })
      .catch(() => outline.read().catch(() => {}));
  }

  // The form controls of lists and tables write through this.
  setEditDoc({
    get doc() {
      return doc;
    },
    set: (path: Path, value: Json | undefined) => write([{ key: path, value: value ?? null }]),
    unset: (path: Path) => write([{ key: path, value: null }]),
    length: 0,
    height: 0,
    heightLocked: false,
  });

  const sorted = $derived.by(() => {
    const s = split(part.fields);
    return { numbers: sortNumbers(part.table, s.numbers), ...sortRest(s.rest) };
  });
  const q = $derived(search.trim().toLowerCase());
  const has = (f: { key: string; help?: string }) => !q || f.key.toLowerCase().includes(q) || nameOf(f.key).toLowerCase().includes(q);
  const numberSet = (r: NumberRow) => numberText(doc, r.key) !== "";
  const numbers = $derived(sorted.numbers.filter((r) => has(r) && (!changedOnly || numberSet(r))));
  const within = (f: Field): boolean => has(f) || (f.kind === "object" && (f.fields ?? []).some(has));
  const isSet = (path: Path) => getAt(doc, path) !== undefined;
  const listed = (f: Field) => within(f) && (!changedOnly || isSet([f.key]));
  const first = $derived(sorted.first.filter(listed));
  const rest = $derived(sorted.rest.filter(listed));
  const count = $derived(sorted.numbers.filter(numberSet).length + [...sorted.first, ...sorted.rest].filter((f) => isSet([f.key])).length);

  const plainTable = (f: Field) => f.kind === "object" && (f.fields ?? []).length > 0 && (f.fields ?? []).every(isSimple);
  const gameAt = (path: Path): GameValue | undefined => part.game[path.join(".")];

  const noteOf = (v: GameValue | undefined) => (v?.note ? t(`modengine.inspector.note_${v.note}`) : undefined);

  function typed(r: NumberRow, text: string) {
    const game = left(part, doc, r.key).value?.value as Json | undefined;
    const edits = numberEdits(r, percentOf(text, numberText(doc, r.key) ?? "", game, r.field), game);
    if (!edits) {
      bad = { ...bad, [r.key]: text };
      return;
    }
    const { [r.key]: _, ...others } = bad;
    bad = others;
    write(edits);
  }

  function put(f: Field, path: Path, text: string) {
    const game = gameAt(path)?.value as Json | undefined;
    const number = f.kind === "number" || f.kind === "integer";
    const edits = fieldEdits(f, path as KeyStep[], number ? percentOf(text, show(getAt(doc, path)), game, f) : text, game);
    const key = path.join(".");
    if (!edits) {
      bad = { ...bad, [key]: text };
      return;
    }
    const { [key]: _, ...others } = bad;
    bad = others;
    write(edits);
  }

  let theirs = $state.raw<Obj>({});
  $effect(() => {
    void outline.rev;
    const p = beside?.part;
    if (!p) return void (theirs = {});
    let gone = false;
    read(p).then((d) => !gone && (theirs = d)).catch(() => {});
    return () => (gone = true);
  });
  /** What the thing compared with has for a number, or for another key. */
  const theirNumber = (key: string) => (beside ? numberText(theirs, key) || gameText(left(beside.part, theirs, key).value) : "");
  /** The same as a field takes it, to write it. */
  function taken(shown: string, v: GameValue | undefined, own: Json | undefined): string {
    const raw = own ?? (v?.value as Json | undefined);
    return typeof raw === "boolean" ? (raw ? "yes" : "no") : own === undefined && shown !== "" ? gameText(v, true) : shown;
  }
  const theirText = (path: Path) => (beside ? show(getAt(theirs, path)) || gameText(beside.part.game[path.join(".")]) : "");

  /** The game has nothing of the kind, a patch or an option: no column for it. */
  const bare = $derived(!beside && part.from === null && Object.keys(part.game).length === 0);

  /** Texts, pictures and sounds take the game's column too: its value stands in the empty field. */
  const roomy = (f: Field) => !beside && (bare || f.kind === "string" && (/^(name|label|title|text|description)$/.test(f.key) || pictureKey(f) !== null || soundKey(f)));

  /** Stands for a choice that is the empty text: picking nothing takes the key away. */
  const PLAIN = "\u0000";

  /** Pieces of the game's code and what goes into it. */
  const CODE = /^(pattern|payload)$/;

  const offers = (f: Field): ComboItem[] => offersFor(f, part.table);

  /** The thing a field's value names. */
  const named = (f: Field, v: Json | undefined) => {
    const kind = typeof v === "string" ? namedKind(f, part.table) : null;
    return kind ? outline.find(kind, v as string, outline.row?.things[0]?.side) : null;
  };
  const portrait = (kind: ThingKind | null, id: string) => {
    const r = kind ? outline.any(kind, id) : null;
    return r ? portraitOf(r, engine.folder, (n) => pictures.game.get(n.toLowerCase())?.sprite) : null;
  };
  const PICTURED = new Set<ThingKind>(["weapon", "vehicle", "soldier"]);

  /** Where a picture's value is: a file of the mod, or one of the game's by name. */
  function pictureAt(v: Json | undefined) {
    if (typeof v !== "string" || !v) return null;
    if (engine.folder && engine.tree.some((e) => e.path === v)) return { source: "workspace" as const, owner: engine.folder, path: v };
    return pictures.game.get(v.toLowerCase())?.sprite ?? null;
  }

  $effect(() => {
    if (part.fields.some((f) => pictureKey(f) || PICTURED.has(namedKind(f, part.table) as ThingKind))) pictures.readGame();
  });

  /** The line a key is on. */
  async function toLine(path: Path, near = false) {
    const p = part;
    const text = await engine.peek(p.file);
    if (text === null) return;
    const at = await placeOf(p, (key) => valuesIn(text, key));
    const line = await call(commands.engineFieldLine(text, [...at.key, ...(path as KeyStep[])]));
    await engine.open(p.file);
    if (line) engine.jumpTo(p.file, line, null, !near, near);
  }

  function menu(e: MouseEvent, key: string, path: Path, text: string, game: GameValue | undefined, put: (text: string) => void, their = "") {
    // A field's own menu has the clipboard's commands for its text.
    if ((e.target as Element).closest("input, textarea")) return;
    e.preventDefault();
    const set = isSet(path);
    onmenu(new DOMRect(e.clientX, e.clientY, 0, 0), [
      { label: t("modengine.outline.go_to_lines"), disabled: !set || !part.file.endsWith(".toml"), onselect: () => void toLine(path).catch(() => {}) },
      { label: t("modengine.inspector.copy_value"), separatorBefore: true, disabled: !set, onselect: () => void navigator.clipboard.writeText(text) },
      { label: t("modengine.inspector.copy_games"), disabled: !game, onselect: () => void navigator.clipboard.writeText(gameText(game, true)) },
      ...(beside ? [{ label: t("modengine.inspector.take_theirs", { name: beside.name }), disabled: !their, onselect: () => put(their) }] : []),
      { label: t("modengine.inspector.paste_value"), onselect: () => void navigator.clipboard.readText().then((s) => s.trim() && put(s.trim())).catch(() => toasts.info(t("modengine.common.press_paste"))) },
      { label: t("modengine.inspector.copy_key"), onselect: () => void navigator.clipboard.writeText(key) },
      { label: resetText(nameOf(key), !!game), separatorBefore: true, disabled: !set, onselect: () => write([{ key: path, value: null }]) },
    ]);
  }

  /** Up and down change a number in its field, from the game's where it is not set; Shift goes by ten. */
  function nudge(e: KeyboardEvent & { currentTarget: HTMLInputElement }, game: GameValue | undefined, adds = false) {
    const el = e.currentTarget;
    const written = () => el.dispatchEvent(new Event("change", { bubbles: true }));
    if (e.key === "Enter") return written();
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    const next = nudged(el.value, ((e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 10 : 1)) as 1 | -1 | 10 | -10, game?.value as Json | undefined, adds);
    if (next === null) return;
    e.preventDefault();
    el.value = next;
    // A value set by code makes no change event of its own when the field is left.
    if (el.dataset.nudged) return;
    el.dataset.nudged = "1";
    el.addEventListener("blur", () => (delete el.dataset.nudged, written()), { once: true });
  }

  const title = $derived(
    part.table === "soldiers" ? t("modengine.inspector.numbers")
    : part.table === "units" ? t("modengine.inspector.looks")
    : part.table === "bodies" ? t("modengine.inspector.body")
    : labelOf(part.table || part.file.replace(/\.\w+$/, "")),
  );

  const resetText = (key: string, theirs: boolean) => (theirs ? t("modengine.inspector.reset", { key }) : t("modengine.inspector.take_out", { key }));
  const say = (key: string, help: string) => () => onhint({ key, help: aboutOf(part.table, key, help) });
  /** The key as the file has it, and what it does. */
  const hover = (key: string, help: string) => [key, aboutOf(part.table, key, help)].filter(Boolean).join("\n");
  /** The table that is another row's already, and that row. */
  const takes = $derived(part.make && "table" in part.make ? [...part.make.table, part.make.id].filter((k) => typeof k === "string").join(".") : "");
  const other = $derived(part.taken && outline.row ? (outline.mine.get(outline.row.group) ?? []).find((r) => r.id === outline.row?.id && r.things.some((x) => x.file === part.file && x.key.at(-2) === part.table)) : undefined);
  const where = $derived(part.at ? (part.at.length ? `[${part.at.filter((k) => typeof k === "string").join(".")}]` : "") : "");
</script>

{#snippet name(key: string, help: string, set: boolean, depth: number, reset: () => void, theirs: boolean, stat = false)}
  <span class="key" style:padding-left={`calc(${depth} * var(--qm-space-4))`} title={hover(key, help)}>{nameOf(key, stat)}</span>
  {#if set}<IconButton class="undo" icon={IconReset} label={resetText(nameOf(key, stat), theirs)} onclick={reset} />{/if}
{/snippet}

{#snippet control(f: Field, path: Path)}
  {@const v = getAt(doc, path)}
  {@const key = path.join(".")}
  {@const label = nameOf(f.key, false)}
  {@const picture = pictureKey(f)}
  {@const list = f.kind === "bool" ? [] : offers(f)}
  {#if picture}
    <button
      type="button"
      class="thumb"
      title={t("modengine.pictures.pick")}
      aria-label={`${label}: ${t("modengine.pictures.pick")}`}
      onfocus={say(f.key, f.help)}
      onclick={() => onpicture({ now: typeof v === "string" ? v : "", game: picture.game, onpick: (s) => put(f, path, s) })}
    >
      <Picture of={pictureAt(v ?? (gameAt(path)?.value as Json | undefined))} />
    </button>
  {/if}
  {#if (f.kind === "enum" && list.length === 0) || f.kind === "bool"}
    <select aria-label={label} value={f.kind === "bool" ? (v === true ? "yes" : v === false ? "no" : "") : typeof v === "string" ? v : ""} onfocus={say(f.key, f.help)} onchange={(e) => put(f, path, e.currentTarget.value)}>
      <option value=""></option>
      {#if f.kind === "bool"}
        <option value="yes">{t("modengine.maps_editor.yes")}</option>
        <option value="no">{t("modengine.maps_editor.no")}</option>
      {:else}
        {#each f.options ?? [] as o (o)}<option value={o}>{words(o)}</option>{/each}
      {/if}
    </select>
  {:else if list.length > 0}
    {@const kind = namedKind(f, part.table)}
    {#snippet mark(i: ComboItem)}<Picture of={portrait(kind, i.value)} lazy />{/snippet}
    <Combo
      {label}
      value={show(v)}
      items={list}
      many={f.kind === "strings" || f.kind === "kinds"}
      placeholder={roomy(f) ? gameText(gameAt(path)) : ""}
      mark={kind && PICTURED.has(kind) ? mark : undefined}
      onfocus={() => {
        say(f.key, f.help)();
        readOffers(f, part.table);
      }}
      onchange={(s) => put(f, path, s)}
    />
    {@const to = named(f, v)}
    {#if to}<IconButton class="undo" icon={IconChevronRight} label={t("modengine.inspector.go_to", { name: to.label })} onclick={() => void outline.show(to).catch(() => {})} />{/if}
  {:else if CODE.test(f.key) || /^(text|description)$/.test(f.key) || (typeof v === "string" && v.includes("\n"))}
    <textarea class={{ code: CODE.test(f.key) }} aria-label={label} rows="1" spellcheck={!CODE.test(f.key)} placeholder={gameText(gameAt(path))} value={typeof v === "string" ? v : ""} onfocus={say(f.key, f.help)} onchange={(e) => put(f, path, e.currentTarget.value)}></textarea>
  {:else}
    <input
      type="text"
      aria-label={label}
      class:bad={bad[key] !== undefined}
      aria-invalid={bad[key] !== undefined ? "true" : undefined}
      title={bad[key] !== undefined ? t("modengine.inspector.not_a_number") : undefined}
      spellcheck="false"
      placeholder={f.kind === "strings" || f.kind === "kinds" ? t("modengine.maps_editor.comma_list") : roomy(f) ? gameText(gameAt(path)) : ""}
      value={bad[key] ?? show(v)}
      onfocus={() => {
        say(f.key, f.help)();
        readOffers(f, part.table);
      }}
      onmousedown={f.kind === "number" || f.kind === "integer" ? pickAll : undefined}
      onkeydown={f.kind === "number" || f.kind === "integer" ? (e) => nudge(e, gameAt(path)) : undefined}
      onchange={(e) => put(f, path, e.currentTarget.value)}
    />
  {/if}
  {#if soundKey(f)}<SoundButton name={typeof v === "string" ? v : ((gameAt(path)?.value as string | null) ?? "")} />{/if}
{/snippet}

{#snippet property(f: Field, path: Path, depth: number)}
  {@const set = isSet(path)}
  {@const game = gameAt(path)}
  {#if isSimple(f)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class={["row", { set, roomy: roomy(f) }]} onpointerenter={say(f.key, f.help)} oncontextmenu={(e) => menu(e, f.key, path, show(getAt(doc, path)), game, (s) => put(f, path, s), taken(theirText(path), beside?.part.game[path.join(".")], getAt(theirs, path)))}>
      <div class="name">{@render name(f.key, f.help, set, depth, () => write([{ key: path, value: null }]), !!game)}</div>
      {#if beside}<div class="game" title={theirText(path)}><span>{theirText(path)}</span></div>
      {:else if !roomy(f)}<div class="game" title={noteOf(game) ?? gameText(game)}><span>{gameText(game)}</span></div>{/if}
      <div class="value">{@render control(f, path)}</div>
    </div>
  {:else}
    {@const id = path.join(".")}
    {@const shown = open[id] ?? (q !== "" || (plainTable(f) && (set || Object.keys(part.game).some((k) => k.startsWith(`${id}.`)))))}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class={["row", { set, roomy: bare }]} onpointerenter={say(f.key, f.help)}>
      <div class="name">
        <button type="button" class="more" style:margin-left={`calc(${depth} * var(--qm-space-4))`} aria-expanded={shown} onclick={() => (open = { ...open, [id]: !shown })}>
          {#if shown}<IconChevronDown />{:else}<IconChevronRight />{/if}<span class="key" title={hover(f.key, f.help)}>{nameOf(f.key, false)}</span>
        </button>
        {#if set}<IconButton class="undo" icon={IconReset} label={resetText(nameOf(f.key, false), !!game || Object.keys(part.game).some((k) => k.startsWith(`${id}.`)))} onclick={() => write([{ key: path, value: null }])} />{/if}
      </div>
      {#if !bare}<div class="game" title={noteOf(game) ?? gameText(game)}><span>{gameText(game)}</span></div>{/if}
      <div class="value sum">{set ? show(getAt(doc, path)) || t("modengine.inspector.set") : ""}</div>
    </div>
    {#if shown && plainTable(f)}
      {#each f.fields ?? [] as sub (sub.key)}
        {#if (has(f) || has(sub)) && (!changedOnly || isSet([...path, sub.key]))}{@render property(sub, [...path, sub.key], depth + 1)}{/if}
      {/each}
    {:else if shown}
      <div class="wide"><SchemaField field={f} path={path.slice(0, -1)} keep={0} parent={String(path.at(-2) ?? part.table)} /></div>
    {/if}
  {/if}
{/snippet}

<section class="part">
  <header class="qm-band">
    <button type="button" class="more" aria-expanded={!folded} onclick={() => (folded = !folded)}>
      {#if folded}<IconChevronRight />{:else}<IconChevronDown />{/if}
      <h3 title={title}>{title}</h3>
    </button>
    <span class="file" title={`${part.file} ${where}`}>{part.file}</span>
    {#if count > 0}<span class="count">{t("modengine.inspector.n_set", { count })}</span>{/if}
  </header>
  {#if !folded && broken}
    <p class="broken">{t("modengine.inspector.broken", { file: part.file })} <button type="button" class="qm-link" onclick={() => void outline.goTo(outline.problems.find((d) => d.path === part.file && d.severity === "error"))}>{t("modengine.inspector.show_mistake")}</button></p>
  {/if}
  {#if !folded && part.taken}
    <p class="taken">{part.taken === "both" ? t("modengine.inspector.taken_both", { file: part.file, table: `[${takes}]` }) : t("modengine.inspector.taken_side", { file: part.file, table: `[${takes}]`, side: part.taken === "axis" ? t("modengine.outline.side_axis") : t("modengine.outline.side_allied") })} {#if other}<button type="button" class="qm-link" onclick={() => outline.pick(other)}>{t("modengine.inspector.go_to", { name: other.label })}</button>{/if}</p>
  {/if}
  {#if !folded && ready}
   <div class="rows" inert={broken || part.taken !== undefined}>
    <div class={["cols", { roomy: bare }]} aria-hidden="true">
      <span>{t("modengine.inspector.property")}</span>
      {#if bare}<span>{t("modengine.inspector.value")}</span>
      {:else}
      <span title={beside?.name}>{beside ? beside.name : part.from ? t("modengine.outline.from", { name: words(part.from) }) : t("modengine.inspector.the_games_value")}</span>
      <span>{t("modengine.inspector.new_value")}</span>
      {/if}
    </div>
    {#each first as f (f.key)}{@render property(f, [f.key], 0)}{/each}
    {#each numbers as r (r.key)}
      {@const text = numberText(doc, r.key)}
      {@const set = text !== ""}
      {@const alone = left(part, doc, r.key)}
      {@const game = alone.value}
      {@const at = ["stats", "scale", "add"].find((w) => isSet([w, r.key])) ?? "stats"}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class={["row", { set, roomy: bare }]} onpointerenter={say(r.key, r.field.help)} oncontextmenu={(e) => menu(e, r.key, [at, r.key], text ?? "", game, (s) => typed(r, s), beside ? numberText(theirs, r.key) || gameText(left(beside.part, theirs, r.key).value, true) : "")}>
        <div class="name">{@render name(r.key, r.field.help, set, 0, () => typed(r, ""), !!game, true)}</div>
        {#if beside}<div class="game" title={theirNumber(r.key)}><span>{theirNumber(r.key)}</span></div>
        {:else if !bare}<div class="game" title={alone.with ? t("modengine.inspector.goes_with", { name: nameOf(alone.with) }) : (noteOf(game) ?? gameText(game))}><span>{gameText(game)}</span></div>{/if}
        <div class="value">
          {#if text === null}
            <span class="sum">{t("modengine.inspector.set")}</span>
          {:else if r.field.options?.length && r.key !== "rgCapable"}
            <select aria-label={nameOf(r.key)} value={getAt(doc, ["stats", r.key]) === "" ? PLAIN : text} onfocus={say(r.key, r.field.help)} onchange={(e) => (e.currentTarget.value === PLAIN ? write([...(numberEdits(r, "") ?? []).filter((x) => x.key[0] !== "stats"), { key: ["stats", r.key], value: "" }]) : typed(r, e.currentTarget.value))}>
              <option value=""></option>
              {#each r.field.options as o (o)}<option value={o || PLAIN}>{o ? words(o) : t("modengine.inspector.plain")}</option>{/each}
            </select>
          {:else if r.key === "rgCapable"}
            <select aria-label={nameOf(r.key)} value={text} onfocus={say(r.key, r.field.help)} onchange={(e) => typed(r, e.currentTarget.value)}>
              <option value=""></option>
              <option value="1">{t("modengine.maps_editor.yes")}</option>
              <option value="0">{t("modengine.maps_editor.no")}</option>
            </select>
          {:else}
            <input
              type="text"
              aria-label={nameOf(r.key)}
              class:bad={bad[r.key] !== undefined}
              aria-invalid={bad[r.key] !== undefined ? "true" : undefined}
              title={bad[r.key] !== undefined ? t("modengine.inspector.not_a_number") : undefined}
              spellcheck="false"
              value={bad[r.key] ?? text}
              onfocus={say(r.key, r.field.help)}
              onmousedown={pickAll}
              onkeydown={(e) => nudge(e, game, r.add)}
              onchange={(e) => typed(r, e.currentTarget.value)}
            />
          {/if}
        </div>
      </div>
    {/each}
    {#each rest as f (f.key)}{@render property(f, [f.key], 0)}{/each}
    {#if numbers.length + first.length + rest.length === 0}<p class="nothing">{changedOnly ? t("modengine.inspector.nothing_changed") : t("modengine.outline.nothing_found")}</p>{/if}
    </div>
  {/if}
</section>

<style>
  .broken {
    margin: 0;
    padding: var(--qm-space-2) var(--qm-space-3);
    color: var(--qm-danger);
    font-size: var(--qm-text-12);
  }

  .taken {
    margin: 0;
    padding: var(--qm-space-2) var(--qm-space-3);
    font-size: var(--qm-text-12);
  }

  .rows[inert] {
    opacity: 0.6;
  }

  .part {
    border-bottom: 1px solid var(--qm-border);
    font-size: var(--qm-text-13);
  }

  header {
    position: sticky;
    top: 0;
    z-index: 2;
    flex-wrap: nowrap;
    background: linear-gradient(var(--qm-band), var(--qm-band)), var(--qm-panel);
  }

  h3 {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--qm-text-13);
  }

  .more {
    display: flex;
    flex: 1 1 auto;
    align-items: center;
    align-self: stretch;
    min-height: 24px;
    gap: var(--qm-space-1);
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    text-align: left;
  }

  .more :global(.qm-icon) {
    flex: none;
  }

  /* Gives way long before the part's name does. */
  .file {
    flex: 0 100 auto;
    min-width: 0;
    margin-left: auto;
    overflow: hidden;
    color: var(--qm-text-muted);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    flex: none;
    font-size: var(--qm-text-12);
  }

  .cols,
  .row {
    display: grid;
    grid-template-columns: minmax(7em, 1.25fr) minmax(4em, 0.8fr) minmax(6em, 1.1fr);
    border-bottom: 1px solid var(--qm-border);
  }

  @container inspector (max-width: 18em) {
    .cols,
    .row {
      grid-template-columns: minmax(0, 1.5fr) minmax(0, 0.65fr) minmax(0, 0.9fr);
    }
  }

  .cols {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .cols span {
    padding: 2px var(--qm-space-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cols span:first-child {
    padding-left: var(--qm-space-3);
  }

  .cols span + span,
  .row > div + div {
    border-left: 1px solid var(--qm-border);
  }

  .row {
    min-height: var(--qm-row-h);
  }

  .row:hover {
    background: var(--qm-hover);
  }

  .name {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-width: 0;
    padding: 2px 2px 2px var(--qm-space-3);
  }

  .key {
    min-width: 0;
    overflow-wrap: anywhere;
    line-height: 1.25;
  }

  .set .key {
    font-weight: 600;
  }

  .name :global(.undo) {
    flex: none;
    width: 22px;
    height: 22px;
  }

  .roomy {
    grid-template-columns: minmax(7em, 1.25fr) minmax(10em, 1.9fr);
  }

  @container inspector (max-width: 18em) {
    .roomy {
      grid-template-columns: minmax(0, 1.25fr) minmax(0, 1.9fr);
    }
  }

  .game {
    display: flex;
    align-items: center;
    min-width: 0;
    padding: 0 var(--qm-space-2);
    color: var(--qm-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .game span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .value {
    display: flex;
    align-items: stretch;
    min-width: 0;
  }

  .value :global(.undo) {
    flex: none;
    align-self: center;
    width: 22px;
    height: 22px;
  }

  .thumb {
    flex: none;
    width: 3.4em;
    min-height: calc(var(--qm-row-h) + 6px);
    padding: 2px;
    border: 0;
    border-right: 1px solid var(--qm-border);
    background: var(--qm-canvas);
  }

  .thumb:hover {
    background: var(--qm-hover);
  }

  .thumb:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  .value :global(input),
  .value select,
  .value textarea {
    flex: 1;
    width: 100%;
    min-width: 0;
    padding: 0 var(--qm-space-2);
    border: 0;
    border-radius: 0;
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
  }

  .value textarea {
    min-height: var(--qm-row-h);
    max-height: 12em;
    padding: 5px var(--qm-space-2);
    field-sizing: content;
    resize: none;
  }

  .value :global(:is(input, select, textarea):focus-visible) {
    box-shadow: inset var(--qm-focus-ring);
  }

  .set .value :global(:is(input, select, textarea)) {
    font-weight: 600;
  }

  .value input.bad {
    box-shadow: inset 0 0 0 2px var(--qm-danger);
  }

  .sum {
    padding: 0 var(--qm-space-2);
    overflow: hidden;
    line-height: var(--qm-row-h);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .wide {
    padding: var(--qm-space-2) var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
  }

  .nothing {
    margin: 0;
    padding: var(--qm-space-2) var(--qm-space-3);
    color: var(--qm-text-muted);
  }

  .value textarea.code {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    font-weight: 400;
    white-space: pre;
  }

  /* The game's own value, where a new one would stand: read as often as the numbers beside it. */
  input::placeholder,
  textarea::placeholder {
    color: var(--qm-text-muted);
    opacity: 1;
  }
</style>
