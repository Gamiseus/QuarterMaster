<script lang="ts">
  // What is picked in the Outline, key by key: the game's value beside the mod's, and a new one is
  // typed in its place. What the mod has no table for yet gets one with the first value.
  import { qm, t } from "../../lib/i18n.svelte";
  import { IconDanger, IconFile, IconWarn } from "../../components/icons";
  import { Badge, Button, Combo, IconButton, Menu, type MenuItem } from "../../components/ui";
  import { partsOf, gameKindsOf } from "../../lib/engine/inspect";
  import { linesOf, portraitOf, toolOf, usersOf, type Row } from "../../lib/engine/things";
  import { engine } from "../../lib/stores/engine.svelte";
  import { layout } from "../../lib/stores/layout.svelte";
  import { detailOf, kindLabel, outline } from "../../lib/stores/outline.svelte";
  import { pictures } from "../../lib/stores/pictures.svelte";
  import InspectorPart from "./InspectorPart.svelte";
  import KindIcon from "./KindIcon.svelte";
  import Picture from "./Picture.svelte";
  import PicturePicker, { type PictureAsk } from "./PicturePicker.svelte";
  import SoundButton from "./SoundButton.svelte";

  let search = $state("");
  let changedOnly = $state(false);
  let menu = $state<{ at: DOMRect; items: MenuItem[] } | null>(null);
  let picking = $state<PictureAsk | null>(null);
  let hint = $state<{ key: string; help: string } | null>(null);

  const row = $derived(outline.row);
  const parts = $derived(row && outline.data ? partsOf(row, { outline: outline.data, game: outline.game }) : []);
  /** The thing whose values stand in the place of the game's, by its row, while things of its kind are shown. */
  let compared = $state<string | null>(null);
  let comparing = $state(false);
  const others = $derived(comparing && row ? [...(outline.mine.get(row.group) ?? []), ...outline.games(row.group)].filter((r) => r.key !== row.key) : []);
  /** Each by a name of its own: some of the game's have the same one. */
  const names = $derived.by(() => {
    const said = others.map((r) => [r.label, detailOf(r)].filter(Boolean).join(", "));
    return new Map(others.map((r, i) => [said.indexOf(said[i]) === said.lastIndexOf(said[i]) ? said[i] : `${said[i]} (${r.id})`, r]));
  });
  const other = $derived(others.find((r) => r.key === compared) ?? null);
  const otherParts = $derived(other && outline.data ? partsOf(other, { outline: outline.data, game: outline.game }) : []);
  const besideOf = (table: string) => {
    const p = other && otherParts.find((x) => x.table === table);
    return p && other ? { part: p, name: other.label } : null;
  };
  const reading = $derived(row !== null && gameKindsOf(row.group).some((k) => outline.game[k] === undefined));
  const users = $derived(row ? usersOf(row, [...outline.mine.values()].flat()) : []);
  const uses = $derived(row ? row.things.flatMap((x) => x.uses.flatMap((u) => outline.find(u.kind, u.id, x.side) ?? [])).filter((r, i, all) => all.indexOf(r) === i && r !== row) : []);
  const problems = $derived(
    row ? outline.problems.filter((p) => p.severity !== "info" && row.things.some((x) => x.file === p.path && x.line > 0 && p.line !== null && p.line >= x.line && p.line <= x.end_line)) : [],
  );
  const sounds = $derived(row?.group === "sound" ? [...new Set(row.things.flatMap((x) => [x.file, ...x.files]))].filter((f) => /\.(ogg|wav|mp3|flac)$/i.test(f)) : []);
  const says = $derived.by(() => {
    if (!row) return "";
    if (row.things.length === 0) return t("modengine.inspector.the_games");
    if (row.replaces) return row.replaces === row.id ? t("modengine.inspector.changes_the_games") : t("modengine.outline.in_place_of", { name: row.game?.name ?? row.replaces });
    return row.group === "mod" ? "" : t("modengine.outline.new_one");
  });

  const portrait = $derived(row ? portraitOf(row, engine.folder, (n) => pictures.game.get(n.toLowerCase())?.sprite) : null);

  /** A row that is a picture shows it whole. */
  const picture = $derived(row?.group === "sprite" ? portrait : null);

  $effect(() => {
    void row?.key;
    hint = null;
    if (row && ["weapon", "vehicle", "soldier", "structure"].includes(row.group)) pictures.readGame();
  });
</script>

<section class="inspector" aria-label={t("modengine.inspector.inspector")}>
  {#if !row}
    <div class="none">
      <p>{t("modengine.inspector.nothing_picked")}</p>
      {#if !outline.withGame}<Button size="sm" onclick={() => ((layout.showLeft = true), (layout.tab = "outline"), (outline.withGame = true))}>{t("modengine.outline.show_the_games")}</Button>{/if}
    </div>
  {:else}
    <header class="head">
      {#if portrait && !picture}<span class="portrait"><Picture of={portrait} /></span>{:else}<KindIcon kind={row.things[0]?.kind ?? row.group} />{/if}
      <div class="who">
        <h2 title={row.game?.about ? `${row.label}\n${row.game.about}` : row.label}>{row.label}</h2>
        <p>
          <span>{kindLabel(row.group)}</span>
          {#if row.id && row.id !== row.label}<code>{row.id}</code>{/if}
          {#if says}<Badge tone={row.things.length > 0 ? "info" : "neutral"}>{says}</Badge>{/if}
        </p>
      </div>
      {#if linesOf(row) && (engine.view !== "files" || toolOf(row))}
        <IconButton icon={IconFile} label={t("modengine.outline.go_to_lines")} onclick={() => void outline.lines(row).catch(() => {})} />
      {/if}
      {#if toolOf(row) && engine.view === "files"}
        <Button size="sm" variant="ghost" onclick={() => void outline.view(row).catch(() => {})}>{t("modengine.inspector.show")}</Button>
      {/if}
    </header>
    {#if parts.length > 0}
      <div class="tools">
        <input type="search" placeholder={t("modengine.inspector.search")} aria-label={t("modengine.inspector.search")} bind:value={search} />
        <label><input type="checkbox" class="qm-check" bind:checked={changedOnly} /> {t("modengine.inspector.changed_only")}</label>
        <label><input type="checkbox" class="qm-check" bind:checked={comparing} /> {t("modengine.inspector.compare")}</label>
        {#if comparing}
          <Combo label={t("modengine.inspector.compare_with")} placeholder={t("modengine.inspector.compare_with")} value={[...names].find(([, r]) => r === other)?.[0] ?? ""} items={[...names.keys()].map((value) => ({ value, label: "" }))} onchange={(s) => (compared = names.get(s)?.key ?? null)} />
        {/if}
      </div>
    {/if}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="body">
      {#each problems.slice(0, 3) as p, i (i)}
        <button type="button" class={["problem", p.severity]} onclick={() => void outline.goTo(p)}>
          {#if p.severity === "error"}<IconDanger />{:else}<IconWarn />{/if}
          <span>{qm(p.message)}</span>
        </button>
      {/each}
      {#if problems.length > 3}
        <p class="none"><button type="button" class="qm-link" onclick={() => (engine.panel = "problems")}>{t("modengine.inspector.more_problems", { count: problems.length - 3 })}</button></p>
      {/if}
      {#each sounds as path (path)}
        <div class="sound"><SoundButton name={path} title={t("modengine.sounds.play_yours", { name: path })} /><span>{path}</span></div>
      {/each}
      {#if picture}<div class="whole"><Picture of={picture} alt={row.label} /></div>{/if}
      {#if parts.length === 0 && sounds.length === 0 && !picture}
        <p class="none">{row.things.some((x) => x.by_code) ? t("modengine.outline.by_code_reason") : t("modengine.inspector.no_values")}</p>
      {:else if reading}
        <p class="none" role="status">{t("modengine.inspector.reading")}</p>
      {/if}
      {#each parts as p (`${row.key}|${p.key}`)}
        <InspectorPart part={p} other={besideOf(p.table)} {search} {changedOnly} onhint={(h) => (hint = h)} onmenu={(at, items) => (menu = { at, items })} onpicture={(a) => (picking = a)} />
      {/each}
      {#snippet links(title: string, rows: typeof users)}
        {#if rows.length > 0}
          <section class="links">
            <h3 class="qm-band">{title}</h3>
            {#each rows as r (r.key)}
              <button type="button" onclick={() => void outline.show(r).catch(() => {})}><KindIcon kind={r.group} /><span>{r.label}</span></button>
            {/each}
          </section>
        {/if}
      {/snippet}
      {@render links(t("modengine.inspector.uses"), uses)}
      {@render links(t("modengine.inspector.used_by"), users)}
    </div>
    {#if parts.length > 0}
      <footer>
        {#if hint?.help}<code>{hint.key}</code> {hint.help}{:else}{t("modengine.inspector.typing")}{/if}
      </footer>
    {/if}
  {/if}
</section>

<Menu bind:open={() => menu !== null, (v) => !v && (menu = null)} anchor={menu ? { getBoundingClientRect: () => menu?.at ?? new DOMRect() } : null} label={t("modengine.inspector.property")} items={menu?.items ?? []} />
<PicturePicker bind:ask={picking} />

<style>
  .inspector {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    container: inspector / size;
    font-size: var(--qm-text-13);
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2) var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
  }

  .head > :global(.qm-icon) {
    flex: none;
    margin-top: 2px;
  }

  .portrait {
    flex: none;
    width: calc(var(--qm-text-13) * 6);
    height: calc(var(--qm-text-13) * 3.4);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
  }

  .whole {
    height: min(18em, 40vh);
    margin: var(--qm-space-3);
    border: 1px solid var(--qm-border);
  }

  .who {
    flex: 1;
    min-width: 0;
  }

  .who h2 {
    overflow-wrap: anywhere;
  }

  .who p {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px var(--qm-space-2);
    margin: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .who p > :global(*) {
    min-width: 0;
    overflow-wrap: anywhere;
    white-space: normal;
  }

  .sound {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    padding: var(--qm-space-1) var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
    overflow-wrap: anywhere;
  }

  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-3);
    padding: var(--qm-space-2) var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
    font-size: var(--qm-text-13);
  }

  .tools input[type="search"] {
    flex: 1 1 9em;
    min-width: 0;
    height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
  }

  .tools label {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .body {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden auto;
  }

  .problem {
    display: flex;
    gap: var(--qm-space-2);
    width: 100%;
    padding: var(--qm-space-2) var(--qm-space-3);
    border: 0;
    border-bottom: 1px solid var(--qm-border);
    background: none;
    font-size: var(--qm-text-13);
    text-align: left;
  }

  .problem:hover {
    background: var(--qm-hover);
  }

  .problem:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  .problem :global(.qm-icon) {
    flex: none;
    margin-top: 2px;
    color: var(--qm-warn);
  }

  .problem.error :global(.qm-icon) {
    color: var(--qm-danger);
  }

  .none p {
    margin: 0 0 var(--qm-space-2);
  }

  .none {
    margin: 0;
    padding: var(--qm-space-3);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-13);
  }

  .links h3 {
    font-size: var(--qm-text-13);
  }

  .links button {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    width: 100%;
    min-height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-3);
    border: 0;
    background: none;
    font-size: var(--qm-text-13);
    text-align: left;
  }

  .links button:hover {
    background: var(--qm-hover);
  }

  footer {
    flex: none;
    max-height: 30%;
    min-height: calc(var(--qm-text-12) * 4.6);
    overflow: auto;
    padding: var(--qm-space-2) var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
    background: var(--qm-band);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  footer code {
    color: var(--qm-text);
  }

  /* Little height: the values come before what is said about them (it is in their hover text). */
  @container inspector (max-height: 24em) {
    footer {
      display: none;
    }
  }

  @container inspector (max-height: 17em) {
    .portrait,
    .who p {
      display: none;
    }
  }

  @container inspector (max-width: 18em) {
    .portrait {
      width: calc(var(--qm-text-13) * 3.4);
    }
  }
</style>
