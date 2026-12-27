<script lang="ts">
  // Every sound of the game's, to listen to, with what the mod plays in its place: what is still
  // the game's own is seen at once, the most played first.
  import { t } from "../../lib/i18n.svelte";
  import { call } from "../../lib/api";
  import { commands, type EngineImport, type EngineSound } from "../../lib/bindings";
  import { readPicked } from "../../lib/dragdrop";
  import { Button, LazyRows, Select } from "../../components/ui";
  import { factionPlace } from "../../lib/engine/inspect";
  import { idFrom, routeOf } from "../../lib/engine/newthing";
  import { words, type Row } from "../../lib/engine/things";
  import { engine } from "../../lib/stores/engine.svelte";
  import { layout } from "../../lib/stores/layout.svelte";
  import { live } from "../../lib/stores/live.svelte";
  import { outline } from "../../lib/stores/outline.svelte";
  import SoundButton from "./SoundButton.svelte";
  import ToolHelp from "./ToolHelp.svelte";

  let { folder }: { folder: string } = $props();

  let all = $state.raw<EngineSound[]>([]);
  let group = $state("");
  let which = $state<"all" | "game" | "mine">("all");
  let by = $state<"name" | "played">("name");
  let filter = $state("");
  let error = $state(false);
  let box = $state<HTMLElement | null>(null);
  let input = $state<HTMLInputElement | null>(null);
  /** The sound a file is being picked for. */
  let wanted: EngineSound | null = null;

  // Read again as the mod's files are.
  let seq = 0;
  $effect(() => {
    void outline.rev;
    const n = ++seq;
    call(commands.engineSounds(folder, engine.unsaved))
      .then((got) => n === seq && ((all = got), (error = false)))
      .catch(() => n === seq && (error = true));
  });

  const FOLDERS: Record<string, () => string> = {
    "sounds/vo/allied": () => t("modengine.sounds.allied"),
    "sounds/vo/axis": () => t("modengine.sounds.axis"),
    "sounds/vo/frenchies": () => t("modengine.sounds.french"),
    sounds: () => t("modengine.sounds.effects"),
    music: () => t("modengine.sounds.music"),
  };
  const nameOf = (f: string) => FOLDERS[f]?.() ?? words(f.split("/").pop() ?? f);
  const folders = $derived([...new Set(all.map((s) => s.folder))].sort((a, b) => nameOf(a).localeCompare(nameOf(b))));

  const inGroup = $derived(all.filter((s) => !group || s.folder === group));
  const covered = $derived(inGroup.filter((s) => s.covered > 0).length);
  const q = $derived(filter.trim().toLowerCase());
  const shown = $derived.by(() => {
    const found = inGroup.filter(
      (s) => (which === "all" || (which === "mine" ? s.covered > 0 : s.covered < s.files)) && (!q || [s.name, ...s.played, ...s.mine].some((x) => x.toLowerCase().includes(q))),
    );
    return by === "played" ? [...found].sort((a, b) => b.played.length - a.played.length || a.name.localeCompare(b.name)) : found;
  });

  /** The Outline's row that plays in a sound's place. */
  const rowOf = (s: EngineSound): Row | null =>
    (s.by ? outline.find("sound", s.by) : null) ?? (s.mine[0] ? (outline.inFile(s.mine[0])[0] ?? null) : null);

  /** The files picked, brought into the mod, and a line of its own that plays them for a sound. */
  async function replace(s: EngineSound, picked: EngineImport[]) {
    const route = routeOf("sound", outline.data ? factionPlace(outline.data, null) : null);
    if (!route || picked.length === 0) return;
    const files = await engine.bring(picked);
    if (files.length === 0) return;
    const taken = new Set((outline.mine.get("sound") ?? []).map((r) => r.id));
    const base = idFrom(words(s.name));
    let id = base;
    for (let n = 2; taken.has(id); n++) id = `${base}_${n}`;
    await engine.setFields(route.file, async () => ({ key: route.at(id, 0), first: [] }), [
      { key: ["files"], value: files },
      { key: ["replaces"], value: [s.name] },
    ]);
    await outline.read();
    const row = outline.find("sound", id);
    if (row) outline.pick(row);
    layout.showRight = true;
  }

  function says(s: EngineSound): string {
    if (s.covered === 0) return t("modengine.sounds.the_games");
    if (s.mine.length === 0) return s.covered < s.files ? t("modengine.sounds.silent_some", { count: s.covered, all: s.files }) : t("modengine.sounds.silent");
    return s.covered < s.files ? t("modengine.sounds.some", { count: s.covered, all: s.files }) : t("modengine.sounds.yours");
  }
</script>

<section class="qm-tool" aria-label={t("modengine.sounds.sounds")}>
  <div class="qm-tool-bar" role="toolbar" aria-label={t("modengine.sounds.sounds")}>
    <div class="pick"><Select label={t("modengine.sounds.group")} hideLabel items={[{ value: "", label: t("modengine.sounds.all") }, ...folders.map((f) => ({ value: f, label: nameOf(f) }))]} bind:value={group} /></div>
    <input class="qm-field" type="search" placeholder={t("modengine.outline.filter")} aria-label={t("modengine.outline.filter")} bind:value={filter} />
    <div class="qm-segments" role="group" aria-label={t("common.show")}>
      <button type="button" aria-pressed={which === "all"} onclick={() => (which = "all")}>{t("modengine.sounds.any")}</button>
      <button type="button" aria-pressed={which === "game"} onclick={() => (which = "game")}>{t("modengine.sounds.left")}</button>
      <button type="button" aria-pressed={which === "mine"} onclick={() => (which = "mine")}>{t("modengine.outline.in_this_mod")}</button>
    </div>
    <div class="pick"><Select label={t("modengine.sounds.order")} hideLabel items={[{ value: "name", label: t("modengine.sounds.by_name") }, { value: "played", label: t("modengine.sounds.by_played") }]} bind:value={by} /></div>
    <span class="count" role="status">{t("modengine.sounds.count", { count: covered, all: inGroup.length })}</span>
  </div>
  {#if shown.length === 0}
    <p class="none">{error ? t("modengine.sounds.not_read") : all.length === 0 ? t("modengine.inspector.reading") : t("modengine.outline.nothing_found")}</p>
  {:else}
    <div class="list" bind:this={box} role="list">
      {#snippet line(s: EngineSound)}
        <div class={["row", { own: s.covered > 0 }]} role="listitem">
          <SoundButton name={s.name} count={s.files} title={t("modengine.sounds.play_the_games", { name: s.name })} />
          <span class="who" title={`${s.name}\n${s.folder}`}><b>{s.name}</b>{#if s.files > 1}<small>{t("modengine.sounds.files", { count: s.files })}</small>{/if}</span>
          <span class="where" title={s.played.join("\n")}>{s.played.length > 0 ? s.played.map((p) => p.split(":").pop()).join(", ") : t("modengine.sounds.by_tag")}</span>
          <span class="mine" title={s.mine.join("\n")}>
            {#if s.mine.length > 0}<SoundButton name={s.mine[0]} title={t("modengine.sounds.play_yours", { name: s.mine[0] })} />{/if}
            <span>{says(s)}</span>
          </span>
          <span class="does">
            {#if live.ready}<Button size="sm" variant="ghost" title={t("modengine.live.try")} onclick={() => void live.run(`QM.Sounds.play(${JSON.stringify(s.name)})`)}>{t("modengine.sounds.in_game")}</Button>{/if}
            {#if s.covered === 0}<Button size="sm" variant="ghost" onclick={() => ((wanted = s), input?.click())}>{t("modengine.sounds.replace")}</Button>
            {:else}
              {@const r = rowOf(s)}
              <Button size="sm" variant="ghost" disabled={!r} onclick={() => r && ((layout.showRight = true), outline.pick(r))}>{t("common.edit")}</Button>
            {/if}
          </span>
        </div>
      {/snippet}
      <LazyRows items={shown} key={(s) => s.name} row={line} within={box} height="calc(var(--qm-row-h) + 4px)" />
    </div>
  {/if}
  <input bind:this={input} hidden type="file" multiple accept=".ogg,.wav,.mp3" onchange={() => void readPicked(input).then((files) => (wanted ? replace(wanted, files) : undefined)).catch(() => {})} />
  <ToolHelp text={t("modengine.sounds.how_to")} />
</section>

<style>
  .pick {
    flex: 0 1 13em;
    min-width: 8em;
  }

  .qm-tool-bar .qm-field {
    flex: 1 1 8em;
    min-width: 6em;
  }

  .count {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .list {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: auto;
    container-type: inline-size;
  }

  .none {
    flex: 1;
    margin: 0;
    padding: var(--qm-space-4);
    color: var(--qm-text-muted);
  }

  .row {
    display: grid;
    grid-template-columns: auto minmax(9em, 1.2fr) minmax(0, 1.4fr) minmax(8em, 1fr) minmax(max-content, 11em);
    align-items: center;
    gap: var(--qm-space-2);
    height: calc(var(--qm-row-h) + 4px);
    padding: 0 var(--qm-space-2);
    border-bottom: 1px solid var(--qm-border);
    font-size: var(--qm-text-13);
  }

  .row > span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  b {
    font-weight: 400;
  }

  .own b {
    font-weight: 600;
  }

  small,
  .where,
  .row:not(.own) .mine {
    color: var(--qm-text-muted);
  }

  small {
    margin-left: var(--qm-space-2);
    font-size: var(--qm-text-12);
  }

  .where {
    font-size: var(--qm-text-12);
  }

  .mine {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .mine > span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .does {
    display: flex;
    justify-content: flex-end;
  }

  @container (max-width: 44em) {
    .row {
      grid-template-columns: auto minmax(7em, 1.2fr) minmax(6em, 1fr) minmax(max-content, 6em);
    }

    .where {
      display: none;
    }
  }
</style>
