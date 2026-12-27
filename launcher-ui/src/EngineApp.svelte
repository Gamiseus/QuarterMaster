<script lang="ts">
  // QM Engine's window: the open mod's Outline and Files on the left, its files and tools in
  // tabs, what is picked on the right, problems and the test run below.
  import { Tooltip } from "bits-ui";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { tick, untrack } from "svelte";
  import iconUrl from "./assets/app-icon.svg";
  import FindBox, { type Hit } from "./components/FindBox.svelte";
  import { IconBack, IconChevronDown, IconClose, IconEdit, IconForward, IconLaunch, IconRedo, IconSaves, IconUndo, IconCheck, IconPlus } from "./components/icons";
  import PreLaunchDialog from "./components/PreLaunchDialog.svelte";
  import PutBackDialog from "./components/PutBackDialog.svelte";
  import Toasts from "./components/Toasts.svelte";
  import WindowControls from "./components/WindowControls.svelte";
  import { Button, ConfirmDialog, IconButton, Menu, Menubar, Splitter, type MenuItem } from "./components/ui";
  import { call } from "./lib/api";
  import { commands, type ThingKind } from "./lib/bindings";
  import { onEngineOpen, showLauncher } from "./lib/engine/windows";
  import { TABLE_KINDS } from "./lib/engine/table";
  import { GAME_KIND, GROUPS, type Row } from "./lib/engine/things";
  import { onFileDrop } from "./lib/dragdrop";
  import { isMock } from "./lib/events";
  import { openExternal } from "./lib/external";
  import { qm, t } from "./lib/i18n.svelte";
  import { isPlain, toasts } from "./lib/stores/toasts.svelte";
  import { connectStores, loadStores } from "./lib/stores";
  import { app } from "./lib/stores/app.svelte";
  import { dock } from "./lib/stores/dock.svelte";
  import { engine, isDirty, pluginOf, type EngineTarget, type OpenFile, type Tool } from "./lib/stores/engine.svelte";
  import { game } from "./lib/stores/game.svelte";
  import { layout } from "./lib/stores/layout.svelte";
  import { live } from "./lib/stores/live.svelte";
  import { mapEdits } from "./lib/stores/mapedits.svelte";
  import { kindLabel, outline } from "./lib/stores/outline.svelte";
  import { pictures } from "./lib/stores/pictures.svelte";
  import { places, type Place } from "./lib/stores/places.svelte";
  import { plugins } from "./lib/stores/plugins.svelte";
  import { sessions } from "./lib/stores/sessions.svelte";
  import { search } from "./lib/stores/search.svelte";
  import { sprites } from "./lib/stores/sprites.svelte";
  import { structures } from "./lib/stores/structures.svelte";
  import { studio } from "./lib/stores/studio.svelte";
  import { vehicleEdits } from "./lib/stores/vehicles.svelte";
  import EditorPane from "./screens/modengine/EditorPane.svelte";
  import FileTree from "./screens/modengine/FileTree.svelte";
  import HudView from "./screens/modengine/HudView.svelte";
  import HistoryDialog from "./screens/modengine/HistoryDialog.svelte";
  import InspectorPane from "./screens/modengine/InspectorPane.svelte";
  import MapsView from "./screens/modengine/maps/MapsView.svelte";
  import NewDialog from "./screens/modengine/NewDialog.svelte";
  import ChangesPanel from "./screens/modengine/ChangesPanel.svelte";
  import OutlinePane from "./screens/modengine/OutlinePane.svelte";
  import PluginPanel from "./screens/modengine/PluginPanel.svelte";
  import PluginView from "./screens/modengine/PluginView.svelte";
  import PluginsDialog from "./screens/modengine/PluginsDialog.svelte";
  import SearchPanel from "./screens/modengine/SearchPanel.svelte";
  import ProblemsPanel from "./screens/modengine/ProblemsPanel.svelte";
  import ReleaseView from "./screens/modengine/ReleaseView.svelte";
  import SoundsView from "./screens/modengine/SoundsView.svelte";
  import SpriteView from "./screens/modengine/sprites/SpriteView.svelte";
  import StartPage from "./screens/modengine/StartPage.svelte";
  import StructuresView from "./screens/modengine/structures/StructuresView.svelte";
  import KeysDialog from "./screens/modengine/KeysDialog.svelte";
  import TableView from "./screens/modengine/TableView.svelte";
  import StudioView from "./screens/modengine/studio/StudioView.svelte";
  import TemplateDialog from "./screens/modengine/TemplateDialog.svelte";
  import TestPanel from "./screens/modengine/TestPanel.svelte";
  import UnsavedDialog from "./screens/modengine/UnsavedDialog.svelte";
  import VehiclesView from "./screens/modengine/vehicles/VehiclesView.svelte";

  const WIKI = "https://gamiseus.github.io/wiki/";
  /** Tools that say all about what they show in panels of their own. */
  const OWN_SIDE = new Set<string>(["studio", "maps"]);
  /** The narrowest the middle gets: the inspector gets narrower first, then steps aside. */
  const MIDDLE = 400;

  const TOOLS: { tool: Tool; label: string; title: string }[] = $derived([
    { tool: "studio", label: t("modengine.mod_engine_screen.patch_studio"), title: t("modengine.mod_engine_screen.build_a_patch_to_the") },
    { tool: "sprites", label: t("modengine.mod_engine_screen.sprites"), title: t("modengine.mod_engine_screen.line_a_sprite_up_against") },
    { tool: "vehicles", label: t("modengine.mod_engine_screen.vehicles"), title: t("modengine.mod_engine_screen.put_a_vehicle_together_as") },
    { tool: "structures", label: t("modengine.mod_engine_screen.structures"), title: t("modengine.mod_engine_screen.draw_walls_windows_doors_and") },
    { tool: "maps", label: t("modengine.mod_engine_screen.maps"), title: t("modengine.mod_engine_screen.sketch_the_mod_s_map") },
    { tool: "table", label: t("modengine.table.table"), title: t("modengine.table.title") },
    { tool: "hud", label: t("modengine.hud.hud"), title: t("modengine.hud.title") },
    { tool: "sounds", label: t("modengine.sounds.sounds"), title: t("modengine.sounds.title") },
    { tool: "release", label: t("modengine.mod_engine_screen.release"), title: t("modengine.mod_engine_screen.pack_the_mod_and_open") },
  ]);

  let width = $state(1440);
  let height = $state(900);
  let closing = $state<string | null>(null);
  let adding = $state<ThingKind | null>(null);
  let newOpen = $state(false);
  /** The new one starts from what is picked in the Outline. */
  let addLike = $state(false);
  let reveal = $state<string | null>(null);
  /** The plugin that is asked about before it runs for this mod. */
  let turningOn = $state<string | null>(null);
  let everywhere = $state(false);
  let pluginsOpen = $state(false);
  let keysOpen = $state(false);
  let tabs = $state<HTMLElement | null>(null);
  let pluginShown = $state<string | null>(null);

  const folder = $derived(engine.folder);
  const project = $derived(engine.projects?.projects.find((p) => p.folder === folder) ?? null);
  const title = $derived(engine.target?.kind === "library" ? engine.target.name : (project?.name ?? folder));
  const version = $derived(engine.target?.kind === "library" ? engine.target.version : project?.version);

  // The panes' sizes are kept as they are at 100% text, and grow with it.
  const scale = $derived(app.settings?.text_scale ?? 1);
  const maxLeft = $derived(Math.max(200, Math.round(width * 0.3)));
  const left = $derived(Math.min(layout.left * scale, maxLeft));
  const leftShown = $derived(layout.showLeft || !folder);
  const minRight = $derived(260 * scale);
  const maxRight = $derived(Math.min(width - (leftShown ? left : 0) - Math.max(MIDDLE, 320 * scale), Math.round(width * 0.45)));
  const right = $derived(Math.min(layout.right * scale, maxRight));
  const plugin = $derived(pluginOf(engine.view));
  /** The right pane's tabs: the front tool's panels, then the inspector. */
  const sides = $derived([...(engine.view === "files" ? [] : dock.tabs.map((x) => ({ value: x.id, label: x.label }))), ...(OWN_SIDE.has(engine.view) ? [] : [{ value: "inspector", label: t("modengine.inspector.inspector") }])]);
  /** What the tab picked by hand is kept for: a tool, and with it the kind of thing it shows. */
  const sideKey = $derived(`${engine.view}:${engine.view === "sprites" || engine.view === "vehicles" ? (outline.row?.group ?? "") : ""}`);
  const side = $derived.by(() => {
    const kept = dock.front[sideKey];
    if (sides.some((x) => x.value === kept)) return kept;
    // A soldier's or a vehicle's numbers are changed more often than its pictures.
    return ["sprites:soldier", "vehicles:vehicle"].includes(sideKey) ? (sides.at(-1)?.value ?? "") : (sides[0]?.value ?? "");
  });
  const wantsRight = $derived(folder !== null && layout.showRight && (sides.length > 0 || plugin !== null) && engine.view !== "release");
  const rightShown = $derived(wantsRight && right >= Math.min(minRight, layout.right * scale));
  /** No room for a right pane: it is a third tab of the left one. */
  const folded = $derived(wantsRight && !rightShown);
  const leftTab = $derived(!folder ? "files" : layout.tab === "side" && !folded ? "outline" : layout.tab);
  const maxBottom = $derived(Math.max(120, Math.round(Math.min(height * 0.6, height - 260 * scale))));
  const bottom = $derived(Math.min(layout.bottom * scale, maxBottom));

  const dirtyTool = (x: Tool) => engine.dirtyIn(x);
  const unsaved = $derived(engine.files.filter(isDirty).length + plugins.dirty.length + TOOLS.filter((x) => dirtyTool(x.tool)).length);
  // What can't be done while the game runs says so; the launcher has a banner for it.
  $effect(() => {
    if (!game.banner) return;
    toasts.error(game.banner);
    untrack(() => game.dismissBanner());
  });
  // Nothing left to show in it.
  $effect(() => {
    if (unsaved === 0 && engine.panel === "changes") engine.panel = null;
  });
  /** The last plain message: it goes in the line at the foot, over nothing one works on. */
  const said = $derived.by(() => {
    const last = toasts.items.filter(isPlain).at(-1);
    return last ? qm(last.message) : "";
  });
  const errors = $derived(outline.problems.filter((p) => p.severity === "error").length);
  const warnings = $derived(outline.problems.filter((p) => p.severity === "warning").length);

  $effect(() => {
    const disconnect = connectStores();
    loadStores();
    engine.load().catch(() => {});
    const stop = onEngineOpen((what) => void engine.openAsked(what).catch(() => {}));
    return () => {
      stop();
      disconnect();
    };
  });

  // Unsaved work is asked about before the window goes.
  $effect(() => {
    if (isMock()) return;
    const off = getCurrentWindow().onCloseRequested(async (e) => {
      // The window waits for this to end.
      await engine.settle();
      if (!engine.hasUnsaved) return engine.keep();
      e.preventDefault();
      const leave = engine.confirmLeave();
      call(commands.engineCloseHeard()).catch(() => {});
      if (!(await leave)) return;
      engine.keep();
      await getCurrentWindow().destroy();
    });
    return () => void off.then((f) => f()).catch(() => {});
  });

  // A test that runs, also one started before this window: whether it listens.
  $effect(() => {
    void game.isBusy;
    untrack(() => live.look());
  });

  // What a test would run, read again when the mod or the mod set changes.
  $effect(() => {
    const f = engine.folder;
    void engine.projects;
    if (f) engine.loadTestPlan().catch(() => {});
  });

  // What is open is remembered as it changes, unsaved edits with it.
  let keeping: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    sessions.picked = outline.picked;
    void [engine.settled, engine.view, engine.tools, engine.active, engine.files.map((f) => [f.text, f.savedText])];
    clearTimeout(keeping);
    keeping = setTimeout(() => engine.keep(), 600);
  });

  let again: string | null = null;
  $effect(() => {
    if (!folder) again = null;
    else if (engine.settled && outline.data && outline.folder === folder && again !== folder) {
      again = folder;
      untrack(() => void outline.again().catch(() => {}));
    }
  });

  // Where one has been, once it has settled: to go back to.
  let noting: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void [engine.folder, engine.settled, engine.view, engine.active, outline.picked];
    clearTimeout(noting);
    noting = setTimeout(() => places.note(), 250);
  });

  // Files dropped on the window go into the mod, unless a dialog takes them.
  $effect(() =>
    onFileDrop((e) => {
      if (e.type !== "drop" || engine.target?.kind !== "workspace" || document.querySelector("dialog[open]")) return;
      void bring(e.paths).catch(() => {});
    }),
  );

  // The front tab is always in sight.
  $effect(() => {
    void [engine.view, engine.active, engine.files.length, engine.tools.length, crowded, tabsRoom];
    void tick().then(() => tabs?.querySelector(".current")?.scrollIntoView({ block: "nearest", inline: "nearest" }));
  });

  // A picture painted over outside, or brought in, shows as it is now.
  $effect(() => {
    void engine.tree;
    untrack(() => pictures.forget());
  });

  // The Outline follows the files as they are typed.
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const now = engine.folder !== outline.folder;
    void engine.tree;
    void engine.files.map((f) => [f.text, f.savedText]);
    clearTimeout(timer);
    timer = setTimeout(() => untrack(() => void outline.read().catch(() => {})), now ? 0 : 250);
  });

  // What a plugin draws itself follows the theme and the text size.
  $effect(() => {
    void [app.settings?.theme, app.settings?.text_scale];
    const dark = matchMedia("(prefers-color-scheme: dark)");
    const greet = () => requestAnimationFrame(() => plugins.greet());
    untrack(greet);
    dark.addEventListener("change", greet);
    return () => dark.removeEventListener("change", greet);
  });

  $effect(() => {
    void [layout.left, layout.right, layout.bottom, layout.side, layout.showLeft, layout.showRight, layout.folded, layout.testStart, layout.testCareer, layout.testSend, layout.testFirst, layout.testKept];
    untrack(() => layout.keep());
  });

  async function select(target: EngineTarget) {
    if (!(await engine.confirmLeave())) return;
    await engine.select(target).catch(() => {});
  }

  async function closeMod() {
    if (await engine.confirmLeave()) engine.clear();
  }

  function closeFile(f: OpenFile) {
    if (isDirty(f)) closing = f.path;
    else engine.close(f.path);
  }

  function add(kind: ThingKind | null, like = false) {
    adding = kind;
    addLike = like;
    newOpen = true;
  }

  function showFile(path: string) {
    layout.showLeft = true;
    layout.tab = "files";
    reveal = path;
  }

  async function bring(paths: string[]) {
    const made = await engine.bring(paths.map((path) => ({ name: path.split(/[\\/]/).pop() ?? path, path, data: null })));
    if (made.length > 0) showFile(made[0]);
  }

  /** The tabs, in the order they stand. */
  const opened = $derived.by(() => {
    const name = (path: string) => path.split("/").pop() ?? path;
    const names = engine.files.map((f) => name(f.path));
    return [
      ...engine.tools.flatMap((x) => {
        const info = TOOLS.find((y) => y.tool === x);
        const own = pluginOf(x);
        const live = own ? plugins.live[own] : null;
        const called = own ? (plugins.info(own)?.name ?? own) : "";
        if (!own && !info) return [];
        return { key: x as string, label: info?.label ?? (live?.state.title || called), hover: info?.title ?? called, current: engine.view === x, dirty: info ? dirtyTool(info.tool) : live?.state.dirty === true, show: () => void (engine.view = x), hide: () => void engine.hide(x) };
      }),
      // Two files of one name are told apart by their folder.
      ...engine.files.map((f, i) => ({ key: `file:${f.path}`, label: names.indexOf(names[i]) === names.lastIndexOf(names[i]) ? names[i] : f.path.split("/").slice(-2).join("/"), hover: f.path, current: engine.view === "files" && f.path === engine.active, dirty: isDirty(f), show: () => ((engine.active = f.path), void (engine.view = "files")), hide: () => closeFile(f) })),
    ];
  });
  let tabsRoom = $state(0);
  let crowded = $state(false);
  $effect(() => {
    void [opened.map((x) => x.label), tabsRoom];
    if (!tabs) return;
    // What the button takes is no reason for it.
    const room = tabs.parentElement?.clientWidth ?? tabs.clientWidth;
    crowded = tabs.scrollWidth > room;
  });
  let tabMenu = $state<{ key: string; at: DOMRect } | null>(null);
  const tabItems = $derived.by((): MenuItem[] => {
    const x = opened.find((o) => o.key === tabMenu?.key);
    if (!x) return [];
    const others = opened.filter((o) => o !== x && !o.dirty);
    return [
      { label: t("common.close"), shortcut: "Ctrl+W", onselect: x.hide },
      { label: t("modengine.frame.close_others"), disabled: others.length === 0, onselect: () => (x.show(), others.forEach((o) => o.hide())) },
      { label: t("modengine.outline.show_in_files"), separatorBefore: true, disabled: !x.key.startsWith("file:"), onselect: () => showFile(x.hover) },
      { label: t("modengine.history.earlier"), disabled: !folder || !x.key.startsWith("file:"), onselect: () => (engine.history = x.hover) },
    ];
  });

  function step(by: number) {
    if (opened.length > 1) opened[(opened.findIndex((x) => x.current) + by + opened.length) % opened.length].show();
  }

  /** From one problem to the next, around. */
  let problemAt = -1;
  function nextProblem(by: number) {
    const all = outline.problems.filter((p) => p.path && p.severity !== "info");
    if (all.length === 0) return;
    problemAt = (((problemAt < 0 && by < 0 ? 0 : problemAt) + by) % all.length + all.length) % all.length;
    void outline.goTo(all[problemAt]);
  }

  /** A picture comes with what it is the picture of. */
  function openFile(path: string) {
    if (!/\.(png|jpe?g|bmp)$/i.test(path)) {
      // The keys go to its text.
      return void engine
        .open(path)
        .then(tick)
        .then(() => document.querySelector<HTMLElement>(".work .cm-content")?.focus({ preventScroll: true }))
        .catch(() => {});
    }
    const r = outline.inFile(path)[0];
    if (r) outline.pick(r);
    engine.openSprite(path);
  }

  function showInOutline(path: string) {
    const r = outline.inFile(path)[0];
    if (!r) return;
    layout.tab = "outline";
    outline.pick(r);
  }

  /** A thing gone to by name: its values in front, also where the inspector is a tab of the left pane. */
  async function showThing(r: Row) {
    await outline.show(r).catch(() => {});
    await tick();
    if (folded) layout.tab = "side";
  }

  const saveAll = () => void engine.saveAll().catch(() => {});
  /** The file in front; a tool's work goes with all the rest. */
  const save = () => (engine.view === "files" && engine.active ? void engine.saveAndCheck(engine.active).catch(() => {}) : saveAll());
  const test = () => void engine.test().catch(() => {});
  const send = () => void engine.send().catch(() => {});
  const endTest = () => void live.end().catch(() => {});
  const panel = (p: "problems" | "search" | "test" | "changes") => (engine.panel = engine.panel === p ? null : p);
  /** Looks for what is selected, if it is part of a line; the Patch Studio's texts are the game's. */
  function searchAll() {
    const picked = getSelection()?.toString() ?? "";
    search.open(picked.includes("\n") || picked.length > 100 ? "" : picked, engine.view === "studio" ? true : null);
  }

  const menus = $derived.by(() => {
    const none = !folder;
    const file: MenuItem[] = [
      { label: t("modengine.mod_engine_screen.new_mod_from_a_template"), onselect: () => void engine.openTemplates("new") },
      {
        label: t("modengine.frame.open_mod"),
        disabled: (engine.projects?.projects.length ?? 0) === 0,
        items: (engine.projects?.projects ?? []).map((p, _, all) => ({ label: all.filter((x) => x.name === p.name).length > 1 ? `${p.name} (${p.folder})` : p.name, checked: p.folder === folder, onselect: () => void (p.folder !== folder && select({ kind: "workspace", folder: p.folder })) })),
      },
      { label: t("modengine.mod_engine_screen.open_folder"), disabled: none, onselect: () => void engine.reveal().catch(() => {}) },
      { label: t("common.save"), shortcut: "Ctrl+S", separatorBefore: true, disabled: !engine.hasUnsaved, onselect: save },
      { label: t("modengine.editor_pane.save_all"), shortcut: "Ctrl+Shift+S", disabled: !engine.hasUnsaved, onselect: saveAll },
      { label: t("modengine.frame.close_mod"), separatorBefore: true, disabled: !engine.target, onselect: () => void closeMod() },
      { label: t("modengine.frame.open_launcher"), onselect: () => void showLauncher("mods").catch(() => {}) },
      { label: t("common.settings"), onselect: () => void showLauncher("settings").catch(() => {}) },
    ];
    const edit: MenuItem[] = [
      { label: t("common.undo"), shortcut: "Ctrl+Z", disabled: !engine.canUndo, onselect: () => engine.undo() },
      { label: t("common.redo"), shortcut: "Ctrl+Y", disabled: !engine.canRedo, onselect: () => engine.redo() },
      { label: t("modengine.frame.find"), shortcut: "Ctrl+P", separatorBefore: true, disabled: none, onselect: () => setTimeout(() => document.querySelector<HTMLInputElement>(".toolbar .search input")?.focus()) },
      { label: t("modengine.search.find"), shortcut: "Ctrl+Shift+F", disabled: none, onselect: searchAll },
    ];
    const add_: MenuItem[] = [
      { label: t("modengine.frame.new"), shortcut: "Ctrl+N", disabled: none, onselect: () => add(null) },
      { label: t("modengine.mod_engine_screen.add_example"), description: t("modengine.mod_engine_screen.add_a_small_working_example"), disabled: none, onselect: () => void engine.openTemplates("add") },
      { label: t("modengine.mod_engine_screen.new_mod_from_a_template"), separatorBefore: true, onselect: () => void engine.openTemplates("new") },
    ];
    const mod: MenuItem[] = [
      { label: t("modengine.mod_engine_screen.test_in_game"), shortcut: "F5", disabled: none || (game.isBusy && !live.ready), onselect: test },
      { label: t("modengine.live.send"), shortcut: "Ctrl+F5", description: t("modengine.live.send_title"), disabled: !live.ready, onselect: send },
      { label: t("modengine.live.end"), shortcut: "Shift+F5", disabled: !live.ready, onselect: endTest },
      { label: t("modengine.mod_engine_screen.check"), shortcut: "F7", description: t("modengine.mod_engine_screen.looks_for_mistakes_in_the"), disabled: none || engine.linting, onselect: () => void engine.check() },
      ...TOOLS.map((x, i) => ({ label: x.label, description: x.title, separatorBefore: i === 0 || x.tool === "release", disabled: none, onselect: () => engine.show(x.tool) })),
    ];
    mod.push(
      ...plugins.on.map((p, i) => ({ label: p.name, description: p.about || undefined, separatorBefore: i === 0, onselect: () => plugins.show(p.id) })),
      { label: t("modengine.plugins.manage"), separatorBefore: true, disabled: none, onselect: () => (pluginsOpen = true) },
    );
    const view: MenuItem[] = [
      { label: t("modengine.outline.outline"), shortcut: "Ctrl+Shift+O", checked: layout.showLeft && layout.tab === "outline", onselect: () => pane("outline") },
      { label: t("modengine.mod_engine_screen.files"), shortcut: "Ctrl+Shift+E", checked: layout.showLeft && layout.tab === "files", onselect: () => pane("files") },
      { label: t("modengine.inspector.inspector"), shortcut: "Ctrl+Shift+I", checked: layout.showRight, onselect: () => (layout.showRight = !layout.showRight) },
      { label: t("modengine.editor_pane.problems"), shortcut: "Ctrl+J", checked: engine.panel === "problems", onselect: () => panel("problems") },
      { label: t("modengine.search.search"), checked: engine.panel === "search", onselect: () => panel("search") },
      { label: t("modengine.test_panel.test_run"), checked: engine.panel === "test", onselect: () => panel("test") },
      { label: t("modengine.changes.title"), checked: engine.panel === "changes", disabled: unsaved === 0, onselect: () => panel("changes") },
      { label: t("modengine.frame.reset_panes"), separatorBefore: true, onselect: () => layout.reset() },
    ];
    const help: MenuItem[] = [{ label: t("modengine.keys.keys"), shortcut: "F1", onselect: () => (keysOpen = true) }, { label: t("modengine.frame.wiki"), onselect: () => void openExternal(WIKI) }];
    return [
      { label: t("modengine.frame.file"), items: file },
      { label: t("modengine.frame.edit"), items: edit },
      { label: t("modengine.frame.new"), items: add_ },
      { label: t("modengine.frame.mod"), items: mod },
      { label: t("modengine.mod_engine_screen.view"), items: view },
      { label: t("modengine.frame.help"), items: help },
    ];
  });

  async function turnOff(id: string) {
    await engine.hide(`plugin:${id}`);
    if (!plugins.dirty.includes(id)) await plugins.set(id, false);
  }

  function askPlugin(id: string, forEvery = false) {
    everywhere = forEvery;
    turningOn = id;
  }

  function pane(tab: "outline" | "files") {
    if (layout.showLeft && layout.tab === tab) layout.showLeft = false;
    else {
      layout.showLeft = true;
      layout.tab = tab;
    }
  }

  /** The keys go to the inspector; from there it closes. */
  function toInspector() {
    const pane = () => document.querySelector<HTMLElement>("section.inspector");
    if (layout.showRight && pane()?.contains(document.activeElement)) return void (layout.showRight = false);
    layout.showRight = true;
    dock.front[sideKey] = "inspector";
    if (folded) layout.tab = "side";
    void tick().then(() => pane()?.querySelector<HTMLElement>("input[type=search], button")?.focus());
  }

  /** The keys go to a list's filter; the View menu opens and closes the list. */
  function toList(tab: "outline" | "files") {
    layout.showLeft = true;
    layout.tab = tab;
    void tick().then(() => document.querySelector<HTMLInputElement>("aside input[type=search]")?.select());
  }

  /** A row of the Outline by its key, also one of the game's. */
  const rowAt = (key: string): Row | null => outline.byKey(key);

  /** The last places, each by what was picked there, else by its file or tool. */
  function been(): Hit[] {
    const out: Hit[] = [];
    const add = (p: Place) => {
      const r = p.picked ? rowAt(p.picked) : null;
      const label = r?.label ?? p.file ?? TOOLS.find((x) => x.tool === p.view)?.label;
      const kind = r ? kindLabel(r.group) : t("modengine.frame.been");
      if (label && !out.some((h) => h.label === label && h.kind === kind)) out.push({ key: `p:${JSON.stringify(p)}`, label, kind, go: () => void places.go(p).catch(() => {}) });
    };
    places.recent.forEach(add);
    return out;
  }

  /** The menus' entries, to be found by name. */
  function commandsOf(items: MenuItem[], under = ""): Hit[] {
    return items.flatMap((m) =>
      m.items ? commandsOf(m.items, `${m.label}: `)
      : m.disabled || !m.onselect ? []
      : [{ key: `c:${under}${m.label}`, label: `${under}${m.label}`, kind: t("modengine.frame.command"), keys: m.shortcut, late: true, go: m.onselect }],
    );
  }

  function hits(): Hit[] {
    return [
      ...GROUPS.flatMap(([g]) => (outline.mine.get(g) ?? []).map((r) => ({ key: `t:${r.key}`, label: r.label, also: `${r.id} ${r.replaces ?? ""} ${r.game?.name ?? ""}`, kind: kindLabel(g), go: () => showThing(r) }))),
      ...GROUPS.filter(([g]) => GAME_KIND[g]).flatMap(([g]) => outline.games(g).map((r) => ({ key: `g:${r.key}`, label: r.label, also: r.id, kind: t("modengine.frame.the_games_kind", { kind: kindLabel(g) }), go: () => showThing(r) }))),
      ...engine.tree.filter((e) => !e.folder).map((e) => ({ key: `f:${e.path}`, label: e.path, kind: t("components.search_box.file"), go: () => openFile(e.path) })),
      ...menus.flatMap((m) => commandsOf(m.items)).filter((h, i, all) => all.findIndex((x) => x.key === h.key) === i),
      ...TABLE_KINDS.filter((k) => outline.mine.has(k)).map((k) => ({ key: `b:${k}`, label: kindLabel(k), kind: t("modengine.table.table"), late: true, go: () => ((layout.table = k), engine.show("table")) })),
    ];
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || document.querySelector("dialog[open]")) return;
    const k = e.key.toLowerCase();
    const mod = (e.ctrlKey || e.metaKey) && !e.altKey;
    const typing = (e.target as Element | null)?.closest?.<HTMLElement>("input, textarea, [contenteditable='true']");
    // A field nothing was typed into since it was written has nothing of its own to undo.
    const writing = typing && !(typing.matches("input, textarea") && fresh !== typing);
    if (k === "f1") keysOpen = true;
    else if (k === "f8") nextProblem(e.shiftKey ? -1 : 1);
    else if (e.altKey && !mod && (k === "arrowleft" || k === "arrowright")) void places.step(k === "arrowleft" ? -1 : 1).catch(() => {});
    else if (e.ctrlKey && k === "tab") step(e.shiftKey ? -1 : 1);
    else if (mod && e.shiftKey && k === "o") folder && toList("outline");
    else if (mod && e.shiftKey && k === "e") toList("files");
    else if (mod && e.shiftKey && k === "i") toInspector();
    else if (mod && e.shiftKey && k === "f") folder && searchAll();
    else if (mod && k === "j") folder && panel("problems");
    else if (k === "f5") folder && (e.shiftKey ? live.ready && endTest() : mod ? live.ready && send() : test());
    else if (k === "f7") void engine.check();
    else if (mod && k === "s") (e.shiftKey ? saveAll : save)();
    else if (mod && k === "n") folder && add(null);
    else if (mod && k === "w") {
      if (engine.view !== "files") void engine.hide(engine.view);
      else if (engine.activeFile) closeFile(engine.activeFile);
    } else if (mod && !writing && k === "z" && !e.shiftKey) engine.undo();
    else if (mod && !writing && (k === "y" || k === "z")) engine.redo();
    else return;
    e.preventDefault();
  }

  /** The field with something typed that is not written yet. */
  let fresh: EventTarget | null = null;

  /** The mouse's own buttons for back and forward. */
  function onmouseup(e: MouseEvent) {
    if ((e.button !== 3 && e.button !== 4) || document.querySelector("dialog[open]")) return;
    e.preventDefault();
    void places.step(e.button === 3 ? -1 : 1).catch(() => {});
  }
</script>

<svelte:window bind:innerWidth={width} bind:innerHeight={height} {onkeydown} {onmouseup} oninputcapture={(e) => (fresh = e.target)} onchangecapture={() => (fresh = null)} />

{#snippet sidePane()}
  {#if plugin}
    <PluginPanel id={plugin} name="inspector" label={t("modengine.inspector.inspector")} />
  {:else}
    {@const shown = dock.tabs.find((x) => x.id === side)}
    {#if rightShown || sides.length > 1}
      <div class="heads" role="tablist" aria-label={t("modengine.frame.panels")}>
        {#each sides as x (x.value)}
          <button type="button" role="tab" aria-selected={side === x.value} title={x.label} onclick={() => (dock.front[sideKey] = x.value)}>{x.label}</button>
        {/each}
      </div>
    {/if}
    {#if shown && side !== "inspector"}
      <section class="panel" aria-label={shown.label}>{@render shown.content()}</section>
    {:else}
      <InspectorPane />
    {/if}
  {/if}
{/snippet}

<Tooltip.Provider delayDuration={400} skipDelayDuration={200}>
  <div class="frame" style:--qm-notice-up={folder && engine.panel ? `${bottom}px` : null} style:--qm-sidebar-w-open={`${leftShown ? left : 280 * scale}px`}>
    <header class="titlebar" data-tauri-drag-region>
      <div class="menus" data-tauri-drag-region>
        <img src={iconUrl} alt="" data-tauri-drag-region />
        <Menubar {menus} label={t("modengine.frame.menus")} />
      </div>
      <h1 data-tauri-drag-region>
        {#if title}<span class="mod" data-tauri-drag-region>{title}</span>{#if version}<span class="version" data-tauri-drag-region>{version}</span>{/if}{:else}{t("modengine.mod_engine_screen.mod_engine")}{/if}
      </h1>
      <WindowControls />
    </header>

    {#if folder}
      <div class="toolbar" role="toolbar" aria-label={t("modengine.frame.tools")}>
        <div class="set">
          <Button size="sm" variant="ghost" title="Ctrl+Shift+S" disabled={!engine.hasUnsaved} onclick={saveAll}><IconSaves /> {t("modengine.editor_pane.save_all")}</Button>
          <IconButton icon={IconUndo} label={t("common.undo")} disabled={!engine.canUndo} onclick={() => engine.undo()} />
          <IconButton icon={IconRedo} label={t("common.redo")} disabled={!engine.canRedo} onclick={() => engine.redo()} />
        </div>
        <div class="set"><Button size="sm" variant="ghost" title="Ctrl+N" onclick={() => add(null)}><IconPlus /> {t("modengine.frame.new")}</Button></div>
        <div class="set">
          <Button size="sm" variant="primary" disabled={(game.isBusy && !live.ready) || engine.ending} title={live.ready ? t("modengine.live.again_title") : (qm(engine.testPlan?.message) ?? "F5")} onclick={test}><IconLaunch /> {live.ready ? t("modengine.live.again") : t("modengine.mod_engine_screen.test_in_game")}</Button>
          {#if live.ready}<Button size="sm" variant="ghost" title={`${t("modengine.live.send_title")} (Ctrl+F5)`} disabled={engine.ending} onclick={send}><IconForward /> {t("modengine.live.send")}</Button>{/if}
          {#if live.ready}<Button size="sm" variant="ghost" title="Shift+F5" disabled={engine.ending} onclick={endTest}><IconClose /> {t("modengine.live.end")}</Button>{/if}
          <Button size="sm" variant="ghost" title={t("modengine.mod_engine_screen.looks_for_mistakes_in_the")} disabled={engine.linting} aria-busy={engine.linting} onclick={() => engine.check()}>
            <IconCheck /> {engine.linting ? t("common.checking") : t("modengine.mod_engine_screen.check")}
          </Button>
        </div>
        <div class="set places">
          <IconButton icon={IconBack} label={`${t("modengine.frame.back")} (Alt+Left)`} disabled={!places.canBack} onclick={() => void places.step(-1).catch(() => {})} />
          <IconButton icon={IconForward} label={`${t("modengine.frame.forward")} (Alt+Right)`} disabled={!places.canForward} onclick={() => void places.step(1).catch(() => {})} />
        </div>
        <div class="find"><FindBox before={been} {hits} onopen={() => Promise.all(GROUPS.map(([g]) => outline.readGame(g)))} placeholder={t("modengine.frame.find")} beyond={(text) => ({ key: "s:", label: `"${text}"`, kind: t("modengine.search.find"), go: () => search.open(text) })} shortcut="p" /></div>
      </div>
    {/if}

    {#if !engine.target}
      <main class="start"><StartPage onselect={select} /></main>
    {:else}
      <div class="body">
        {#if leftShown}
          <!-- The notices at its foot lie beside its list, not over it. -->
          <aside style:width={`${left}px`} style:padding-bottom={`${toasts.height}px`}>
            <div class="heads" role="tablist" aria-label={t("modengine.frame.lists")}>
              {#if folder}<button type="button" role="tab" aria-selected={leftTab === "outline"} onclick={() => (layout.tab = "outline")}>{t("modengine.outline.outline")}</button>{/if}
              <button type="button" role="tab" aria-selected={leftTab === "files"} onclick={() => (layout.tab = "files")}>{t("modengine.mod_engine_screen.files")}</button>
              {#if folded}<button type="button" role="tab" aria-selected={leftTab === "side"} title={plugin ? t("modengine.inspector.inspector") : sides.find((x) => x.value === side)?.label} onclick={() => (layout.tab = "side")}>{plugin ? t("modengine.inspector.inspector") : sides.find((x) => x.value === side)?.label}</button>{/if}
            </div>
            {#if folded && leftTab === "side"}
              {@render sidePane()}
            {:else if folder && leftTab === "outline"}
              <OutlinePane onopen={() => folded && (layout.tab = "side")} onnew={add} onfile={showFile} onplugin={askPlugin} />
            {:else}
              <FileTree bind:reveal onoutline={showInOutline} />
            {/if}
          </aside>
          <Splitter bind:value={() => left, (v) => (layout.left = v / scale)} min={200} max={maxLeft} label={t("modengine.frame.left_width")} onreset={() => (layout.left = 280)} />
        {/if}

        <main>
          <div class="strip">
            <div class="tabs" role="tablist" aria-label={t("modengine.editor_pane.open_files")} bind:this={tabs} bind:clientWidth={tabsRoom} onwheel={(e) => tabs && (tabs.scrollLeft += e.deltaY || e.deltaX)}>
              {#each opened as x (x.key)}
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div class={["tab", { current: x.current }]} oncontextmenu={(e) => (e.preventDefault(), (tabMenu = { key: x.key, at: new DOMRect(e.clientX, e.clientY, 0, 0) }))}>
                  <button type="button" role="tab" aria-selected={x.current} title={x.hover} onclick={x.show} onauxclick={(e) => e.button === 1 && x.hide()}>
                    {x.label}{#if x.dirty}<span aria-label={t("modengine.editor_pane.unsaved_changes")}>*</span>{/if}
                  </button>
                  <button type="button" class="x" aria-label={t("modengine.editor_pane.close_tab", { path: x.label })} onclick={x.hide}><IconClose /></button>
                </div>
              {/each}
            </div>
            {#if crowded}
              <Menu label={t("modengine.frame.all_tabs")} align="end" items={opened.map((x) => ({ label: x.dirty ? `${x.label}*` : x.label, checked: x.current, onselect: x.show }))}>
                {#snippet trigger({ props })}<IconButton {...props} icon={IconChevronDown} label={t("modengine.frame.all_tabs")} />{/snippet}
              </Menu>
            {/if}
          </div>
          <div class={["work", { tool: engine.view !== "files" && !plugin }]}>
            {#if folder && engine.view === "studio"}<StudioView {folder} />
            {:else if folder && engine.view === "sprites"}<SpriteView {folder} />
            {:else if folder && engine.view === "vehicles"}<VehiclesView {folder} />
            {:else if folder && engine.view === "structures"}<StructuresView {folder} />
            {:else if folder && engine.view === "maps"}<MapsView {folder} />
            {:else if folder && engine.view === "table"}<TableView />
            {:else if folder && engine.view === "hud"}<HudView {folder} />
            {:else if folder && engine.view === "sounds"}<SoundsView {folder} />
            {:else if folder && engine.view === "release"}<ReleaseView {folder} />
            {:else if folder && plugin}{#key plugin}<PluginView id={plugin} />{/key}
            {:else}<EditorPane onnew={() => add(null)} onfile={openFile} />{/if}
          </div>
        </main>

        {#if rightShown}
          <Splitter after bind:value={() => right, (v) => (layout.right = v / scale)} min={minRight} max={maxRight} label={t("modengine.frame.right_width")} onreset={() => (layout.right = 380)} />
          <aside class="right" style:width={`${right}px`}>{@render sidePane()}</aside>
        {/if}
      </div>

      {#if folder}
        {#if engine.panel}
          <Splitter orientation="horizontal" after bind:value={() => bottom, (v) => (layout.bottom = v / scale)} min={80} max={maxBottom} label={t("modengine.frame.bottom_height")} onreset={() => (layout.bottom = 180)} />
          <section class="bottom" style:height={`${bottom}px`}>
            {#if engine.panel === "problems"}<ProblemsPanel />{:else if engine.panel === "search"}<SearchPanel />{:else if engine.panel === "changes"}<ChangesPanel />{:else}<TestPanel />{/if}
          </section>
        {/if}
        <footer>
          <button type="button" aria-pressed={engine.panel === "problems"} onclick={() => panel("problems")}>
            {t("modengine.editor_pane.problems")}:
            {#if errors + warnings === 0}{engine.linting && !engine.lint ? t("common.checking") : t("common.none")}{:else}<span class={{ bad: errors > 0 }}>{t("modengine.common.errors", { count: errors })}</span>, {t("modengine.common.warnings", { count: warnings })}{/if}
          </button>
          <button type="button" aria-pressed={engine.panel === "search"} title="Ctrl+Shift+F" onclick={() => panel("search")}>{t("modengine.search.search")}</button>
          <button type="button" aria-pressed={engine.panel === "test"} onclick={() => panel("test")}>{t("modengine.test_panel.test_run")}</button>
          <span class="room" role="status" title={said}>{said}</span>
          {#if unsaved > 0}<button type="button" aria-pressed={engine.panel === "changes"} title={t("modengine.changes.title")} onclick={() => panel("changes")}><span><IconEdit /> {t("modengine.frame.unsaved", { count: unsaved })}</span></button>{/if}
          {#if app.info}
            {@const versions = [app.info.game.status === "ready" && app.info.game.data ? `Mud and Blood ${app.info.game.data.version}` : "", `QuarterMaster ${app.info.version}`].filter(Boolean).join(", ")}
            <span class="versions" title={versions}>{versions}</span>
          {/if}
        </footer>
      {/if}
    {/if}

    <NewDialog bind:open={newOpen} kind={adding} like={addLike} />
    <TemplateDialog />
    <UnsavedDialog />
    <HistoryDialog />
    <PreLaunchDialog />
    <PutBackDialog />
    <ConfirmDialog
      bind:open={() => closing !== null, (v) => !v && (closing = null)}
      title={t("modengine.editor_pane.close_without_saving_2")}
      body={closing ? t("modengine.editor_pane.close_body", { name: closing }) : ""}
      confirmLabel={t("modengine.editor_pane.close_without_saving")}
      onconfirm={() => closing && engine.close(closing)}
    />
    <ConfirmDialog
      bind:open={() => turningOn !== null, (v) => !v && (turningOn = null)}
      title={t("modengine.plugins.turn_on_title", { name: plugins.info(turningOn ?? "")?.name ?? "" })}
      body={t("modengine.plugins.turn_on_text")}
      confirmLabel={t("modengine.plugins.turn_on")}
      onconfirm={() => turningOn && plugins.set(turningOn, true, everywhere)}
    />
    <PluginsDialog bind:open={pluginsOpen} bind:picked={pluginShown} onturnon={askPlugin} onturnoff={(id) => turnOff(id).catch(() => {})} />
    <KeysDialog bind:open={keysOpen} />
    <Menu bind:open={() => tabMenu !== null, (v) => !v && (tabMenu = null)} anchor={tabMenu ? { getBoundingClientRect: () => tabMenu?.at ?? new DOMRect() } : null} items={tabItems} />
    <Toasts line={!!engine.target} />
  </div>
</Tooltip.Provider>

<style>
  .frame {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--qm-panel);
  }

  .titlebar {
    display: grid;
    flex: none;
    grid-template-columns: minmax(max-content, 1fr) minmax(0, auto) minmax(max-content, 1fr);
    align-items: center;
    height: max(var(--qm-titlebar-h), calc(var(--qm-row-h) + 6px));
    border-bottom: 1px solid var(--qm-border);
    background: var(--qm-canvas);
    user-select: none;
  }

  .menus {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    height: 100%;
    padding-left: 10px;
  }

  .menus img {
    width: 18px;
    height: 18px;
  }

  h1 {
    display: flex;
    gap: var(--qm-space-2);
    min-width: 0;
    padding: 0 var(--qm-space-3);
    font-family: var(--qm-font-sans);
    font-size: var(--qm-text-13);
  }

  .mod {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .version {
    color: var(--qm-text-muted);
    font-weight: 400;
  }

  .toolbar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-2);
    padding: var(--qm-space-1) var(--qm-space-2);
    border-bottom: 1px solid var(--qm-border);
    background: var(--qm-popover);
  }

  .set {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
    padding-right: var(--qm-space-2);
    border-right: 1px solid var(--qm-border);
  }

  .set:has(+ .places) {
    border-right: 0;
  }

  .places {
    margin-left: auto;
    padding: 0;
    border: 0;
  }

  .set :global(.btn) {
    white-space: nowrap;
  }

  .find {
    flex: 1 1 8em;
    min-width: 0;
    max-width: 26em;
  }

  .start {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: auto;
    background: var(--qm-panel);
  }

  .body {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  aside {
    display: flex;
    flex: none;
    flex-direction: column;
    min-height: 0;
    background: var(--qm-popover);
  }

  aside:not(.right) {
    border-right: 1px solid var(--qm-border);
  }

  .right {
    border-left: 1px solid var(--qm-border);
    background: var(--qm-panel);
  }

  .heads {
    display: flex;
    flex: none;
    border-bottom: 1px solid var(--qm-border);
  }

  .heads button {
    flex: 1;
    min-height: calc(var(--qm-row-h) + 4px);
    padding: 0 var(--qm-space-2);
    border: 0;
    background: var(--qm-band);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-13);
  }

  .heads button {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .panel {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    font-size: var(--qm-text-13);
  }

  .heads button + button {
    border-left: 1px solid var(--qm-border);
  }

  .heads button[aria-selected="true"] {
    background: none;
    color: var(--qm-text);
    font-weight: 600;
  }

  .heads button:focus-visible,
  .tab button:focus-visible,
  footer button:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  main {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--qm-canvas);
  }

  .strip {
    display: flex;
    flex: none;
    align-items: center;
    min-height: calc(var(--qm-row-h) + 5px);
    border-bottom: 1px solid var(--qm-border);
    background: linear-gradient(var(--qm-band), var(--qm-band)), var(--qm-panel);
  }

  .tabs {
    display: flex;
    flex: 1;
    align-self: stretch;
    min-width: 0;
    overflow: auto hidden;
    scrollbar-width: none;
  }

  .tab {
    display: flex;
    flex: none;
    align-items: center;
    border-right: 1px solid var(--qm-border);
    color: var(--qm-text-muted);
  }

  .tab.current {
    background: var(--qm-canvas);
    color: var(--qm-text);
  }

  .tab > button {
    align-self: stretch;
    max-width: 18em;
    padding: 0 var(--qm-space-1) 0 var(--qm-space-3);
    overflow: hidden;
    border: 0;
    background: none;
    color: inherit;
    font-size: var(--qm-text-13);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tab > .x {
    display: grid;
    place-items: center;
    width: 24px;
    padding: 0;
  }

  .tab > .x:hover {
    background: var(--qm-raised);
  }

  .x :global(.qm-icon) {
    width: 12px;
    height: 12px;
  }

  .work {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .work.tool {
    background: var(--qm-panel);
  }

  .bottom {
    display: flex;
    flex: none;
    min-height: 0;
    border-top: 1px solid var(--qm-border);
    background: var(--qm-panel);
  }

  footer {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 var(--qm-space-4);
    height: calc(var(--qm-row-h) - 1px);
    overflow: hidden;
    padding-right: var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
    background: var(--qm-popover);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  footer button {
    min-height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-3);
    border: 0;
    border-right: 1px solid var(--qm-border);
    background: none;
    color: var(--qm-text);
  }

  footer button + button {
    margin-left: calc(-1 * var(--qm-space-4));
  }

  footer button:hover,
  footer button[aria-pressed="true"] {
    background: var(--qm-raised);
  }

  footer span {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .bad {
    color: var(--qm-danger);
  }

  footer > button {
    flex: none;
  }

  /* The first to give way: with no room for it, it wraps out of sight. */
  .versions {
    white-space: nowrap;
  }

  footer button > span:has(:global(svg)) {
    vertical-align: middle;
  }

  .room {
    display: block;
    flex: 1 1 6em;
    min-width: 0;
    overflow: hidden;
    color: var(--qm-text);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
