<script lang="ts">
  // The plugins there are: which are on, adding one, and making one.
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { call } from "../../lib/api";
  import { onFileDrop } from "../../lib/dragdrop";
  import { commands, type PluginInfo } from "../../lib/bindings";
  import { engine } from "../../lib/stores/engine.svelte";
  import { plugins } from "../../lib/stores/plugins.svelte";
  import { Button, ConfirmDialog, Dialog, RadioGroup, Switch, TextField } from "../../components/ui";

  interface Props {
    open?: boolean;
    /** The one to show; it was just added. */
    picked?: string | null;
    /** Asks before a plugin is turned on. */
    onturnon: (id: string, everywhere: boolean) => void;
    /** Closes its view first. */
    onturnoff: (id: string) => Promise<void>;
  }

  let { open = $bindable(false), picked = $bindable(null), onturnon, onturnoff }: Props = $props();

  let making = $state(false);
  let name = $state("");
  let where = $state("folder");
  let error = $state<string | null>(null);
  let removing = $state<PluginInfo | null>(null);
  let over = $state(false);

  const shown = $derived(plugins.info(picked ?? "") ?? plugins.list[0] ?? null);
  /** Without any, there is nothing to list and making one is what is left. */
  const none = $derived(plugins.list.length === 0);
  const live = $derived(shown ? plugins.live[shown.id] : undefined);
  const lines = $derived(shown ? (plugins.printed[shown.id] ?? []) : []);

  $effect(() => {
    if (!open) return;
    untrack(() => {
      making = false;
      error = null;
      plugins.load(engine.folder).catch(() => {});
    });
  });

  $effect(() => {
    if (!open) return;
    return onFileDrop((e) => {
      over = e.type === "enter";
      if (e.type === "drop" && e.paths[0]) void attempt(() => plugins.add(e.paths[0]));
    });
  });

  const FROM = {
    workspace: () => t("modengine.plugins.from_workspace"),
    folder: () => t("modengine.plugins.from_folder"),
    linked: () => t("modengine.plugins.from_linked"),
    library: () => t("modengine.plugins.from_library"),
  };

  async function attempt(what: () => Promise<string | null>) {
    error = null;
    try {
      picked = (await what()) ?? picked;
      making = false;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  async function add(folders: boolean) {
    const paths = await call(commands.pathsPick({ folders, multiple: false, filter: folders ? null : { name: t("modengine.plugins.archive"), extensions: ["zip"] } })).catch(() => []);
    if (paths[0]) await attempt(() => plugins.add(paths[0]));
  }

  async function make() {
    const inMod = where === "mod";
    await attempt(() => plugins.make(name, inMod));
    if (error !== null) return;
    name = "";
    if (inMod) {
      await engine.loadTree();
      await engine.open("editor/main.lua");
      open = false;
    } else if (picked) await plugins.reveal(picked);
  }

  function turn(p: PluginInfo, on: boolean, everywhere: boolean) {
    if (!on) return onturnoff(p.id);
    // One that is on already is known: only where it is on changes.
    if (p.on) return plugins.set(p.id, true, everywhere).catch(() => {});
    return onturnon(p.id, everywhere);
  }

  function view(p: PluginInfo) {
    plugins.show(p.id);
    open = false;
  }
</script>

<Dialog bind:open title={t("modengine.plugins.plugins")} description={t("modengine.plugins.intro")} size={none ? "md" : "xl"} initialFocus="content">
  <div class={["plugins", { over, none }]}>
    {#if !none}<div class="list" role="listbox" aria-label={t("modengine.plugins.plugins")}>
      {#each plugins.list as p (p.id)}
        <button type="button" role="option" aria-selected={!making && p === shown} onclick={() => ((picked = p.id), (making = false))}>
          <span>{p.name}</span>
          <small class={{ bad: p.problem, on: p.on }}>{p.problem ? t("modengine.common.error") : p.on ? t("common.on") : t("common.off")}</small>
        </button>
      {/each}
    </div>{/if}

    <div class="detail">
      {#if error}<p class="bad" role="alert">{error}</p>{/if}
      {#if none}<p>{t("modengine.plugins.none")}</p>{/if}
      {#if making || none}
        <h3>{t("modengine.plugins.make").replace("...", "")}</h3>
        <p>{t("modengine.plugins.make_text")}</p>
        <TextField label={t("common.name")} bind:value={name} spellcheck={false} />
        <RadioGroup
          label={t("modengine.plugins.where")}
          bind:value={where}
          items={[
            { value: "folder", label: t("modengine.plugins.where_folder"), description: t("modengine.plugins.where_folder_text") },
            { value: "mod", label: t("modengine.plugins.where_mod"), description: t("modengine.plugins.where_mod_text") },
          ]}
        />
        <div class="row">
          <Button variant="primary" disabled={name.trim() === ""} onclick={make}>{t("common.create")}</Button>
          {#if !none}<Button variant="ghost" onclick={() => (making = false)}>{t("common.cancel")}</Button>{/if}
        </div>
      {:else if shown}
        <h3>{shown.name} <small>{shown.version}</small></h3>
        {#if shown.about}<p>{shown.about}</p>{/if}
        {#if shown.problem}<p class="bad" role="alert">{shown.problem}</p>
        {:else}
          <div class="switches">
            <Switch label={t("modengine.plugins.this_mod")} checked={shown.on} disabled={shown.everywhere} onCheckedChange={(on) => turn(shown, on, false)} />
            <Switch label={t("modengine.plugins.every")} checked={shown.everywhere} onCheckedChange={(on) => turn(shown, on || shown.on, on)} />
          </div>
        {/if}
        <dl>
          {#if shown.kinds.length > 0}<dt>{t("modengine.plugins.works_on")}</dt><dd>{shown.kinds.map((k) => k.name).join(", ")}</dd>{/if}
          <dt>{FROM[shown.from]()}</dt><dd class="path">{shown.path}</dd>
        </dl>
        <div class="row">
          {#if shown.on && !shown.problem}<Button onclick={() => view(shown)}>{t("modengine.plugins.show")}</Button>{/if}
          {#if live}<Button onclick={() => void plugins.restart(shown.id)}>{t("modengine.plugins.restart")}</Button>{/if}
          <Button onclick={() => void plugins.reveal(shown.id).catch(() => {})}>{t("modengine.plugins.reveal")}</Button>
          {#if shown.from === "folder" || shown.from === "linked"}<Button onclick={() => (removing = shown)}>{t("common.remove_more")}</Button>{/if}
        </div>
        {#if shown.on}
          <h4>{t("modengine.plugins.output")}</h4>
          <pre>{lines.length > 0 ? lines.join("\n") : t("modengine.plugins.no_output")}</pre>
        {/if}
      {/if}
    </div>
  </div>
  {#snippet footer()}
    <div class="add">
      <Button onclick={() => void add(true)}>{t("modengine.plugins.add_folder")}</Button>
      <Button onclick={() => void add(false)}>{t("modengine.plugins.add_zip")}</Button>
      {#if !none}<Button onclick={() => ((making = true), (error = null))}>{t("modengine.plugins.make")}</Button>{/if}
      <Button variant="ghost" onclick={() => void plugins.reveal(null).catch(() => {})}>{t("modengine.plugins.reveal_all")}</Button>
    </div>
    <Button variant="primary" onclick={() => (open = false)}>{t("common.close")}</Button>
  {/snippet}
</Dialog>

<ConfirmDialog
  bind:open={() => removing !== null, (v) => !v && (removing = null)}
  title={t("modengine.plugins.remove_title", { name: removing?.name ?? "" })}
  body={removing?.from === "linked" ? t("modengine.plugins.remove_linked") : t("modengine.plugins.remove_folder")}
  confirmLabel={t("common.remove")}
  onconfirm={async () => {
    if (!removing) return;
    const id = removing.id;
    await engine.hide(`plugin:${id}`);
    // Its work was not to be lost: it stays.
    if (!plugins.dirty.includes(id)) await plugins.remove(id);
  }}
/>

<style>
  .plugins {
    display: grid;
    flex: 1;
    grid-template-columns: minmax(12em, 18em) minmax(0, 1fr);
    gap: var(--qm-space-4);
    min-height: 0;
  }

  .plugins.none {
    grid-template-columns: minmax(0, 1fr);
  }

  .plugins.over {
    outline: 2px dashed var(--qm-accent);
    outline-offset: 4px;
  }

  .list {
    min-height: 0;
    overflow: auto;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
  }

  .list button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-2);
    width: 100%;
    min-height: var(--qm-row-h);
    padding: 2px var(--qm-space-3);
    border: 0;
    border-bottom: 1px solid var(--qm-border);
    background: none;
    font-size: var(--qm-text-13);
    text-align: left;
  }

  .list button:hover {
    background: var(--qm-hover);
  }

  .list button[aria-selected="true"] {
    background: var(--qm-raised);
  }

  .list span {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  small {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    font-weight: normal;
  }

  small.on {
    color: var(--qm-ok);
  }

  .bad,
  small.bad {
    color: var(--qm-danger);
  }

  .detail {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
    min-width: 0;
    min-height: 0;
    padding: 0 var(--qm-space-2);
    overflow: auto;
  }

  .detail > p:not(.bad) {
    color: var(--qm-text-muted);
  }

  h3,
  h4,
  .detail p,
  dl {
    margin: 0;
  }

  h4 {
    padding-top: var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
  }

  .switches,
  .row,
  .add {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-2) var(--qm-space-4);
  }

  .row,
  .add {
    gap: 6px;
  }

  .add {
    flex: 1;
  }

  dl {
    display: grid;
    gap: 2px;
    font-size: var(--qm-text-13);
  }

  dt {
    color: var(--qm-text-muted);
  }

  dd {
    margin: 0 0 var(--qm-space-2);
    overflow-wrap: anywhere;
  }

  .path {
    user-select: text;
  }

  pre {
    flex: 1 0 8em;
    margin: 0;
    padding: var(--qm-space-2) var(--qm-space-3);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-code);
    overflow: auto;
    font-size: var(--qm-text-12);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
