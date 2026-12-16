<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { call } from "../../lib/api";
  import { commands, type LaunchMethodChoice, type ModProfile } from "../../lib/bindings";
  import { Badge, Button, Checkbox, Dialog, Select, StencilHeading, TextField } from "../../components/ui";
  import { app } from "../../lib/stores/app.svelte";
  import { profiles } from "../../lib/stores/profiles.svelte";
  import { saves } from "../../lib/stores/saves.svelte";
  import { jobs } from "../../lib/stores/jobs.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import CompareProfilesDialog from "./CompareProfilesDialog.svelte";
  import ShareCodeDialog from "./ShareCodeDialog.svelte";

  interface Props {
    open?: boolean;
  }

  let { open = $bindable(false) }: Props = $props();

  const DELETE_ACTIVE_REASON = $derived(t("profiles.manage_profiles_dialog.delete_active"));
  const BUILTIN_REASON = $derived(t("profiles.manage_profiles_dialog.builtin"));
  const VANILLA_SLOT = "vanilla";
  /** The Select's value for "New slot on first launch" (stored as an empty slot id). */
  const NEW_SLOT = "__new_slot__";

  const METHODS: { value: LaunchMethodChoice; label: string }[] = $derived([
    { value: "default", label: t("profiles.manage_profiles_dialog.use_default") },
    { value: "steam_url", label: t("common.launch_steam") },
    { value: "direct_exe", label: t("common.launch_direct") },
  ]);

  let selectedId = $state<string | null>(null);
  let doc = $state<ModProfile | null>(null);
  let name = $state("");
  let saveId = $state("");
  let method = $state<LaunchMethodChoice>("default");
  let args = $state("");
  let cloning = $state(false);
  let cloneName = $state("");
  let confirmingDelete = $state(false);
  let busy = $state(false);
  let shareCode = $state("");
  let shareLeftOut = $state<string[]>([]);
  let shareOpen = $state(false);
  /** Export every mod's files, also those Browse can download. */
  let packFiles = $state(false);
  let compareOpen = $state(false);
  let loadSeq = 0;

  const selected = $derived(profiles.list.find((p) => p.id === selectedId) ?? null);
  const isActive = $derived(selected?.is_active ?? false);
  const builtin = $derived(selected?.is_builtin ?? false);
  const canEdit = $derived(app.startupDone && !busy && doc !== null && !builtin);
  // The Vanilla slot belongs to the Vanilla profile: never offered to another one. A profile can
  // also get a fresh slot of its own, created (and named after it) when it first launches.
  const saveItems = $derived([
    ...(saves.list ?? [])
      .filter((s) => builtin || s.profile.id !== VANILLA_SLOT)
      .map((s) => ({ value: s.profile.id, label: s.profile.name })),
    ...(builtin ? [] : [{ value: NEW_SLOT, label: t("common.new_slot") }]),
  ]);
  const linkedOf = (d: ModProfile) => d.linked_save_profile_id || NEW_SLOT;

  function parseArgs(text: string): string[] {
    return text.split(/\s+/).filter(Boolean);
  }

  const settingsDirty = $derived(
    doc !== null &&
      (method !== (doc.launch_method ?? "default") ||
        parseArgs(args).join(" ") !== (doc.custom_launch_args ?? []).join(" ") ||
        saveId !== linkedOf(doc)),
  );
  const renameDirty = $derived(doc !== null && name.trim().length > 0 && name.trim() !== doc.name);

  function apply(d: ModProfile) {
    doc = d;
    name = d.name;
    saveId = linkedOf(d);
    // A stored Vanilla method (old files only) reads as the default.
    method = d.launch_method === "steam_url" || d.launch_method === "direct_exe" ? d.launch_method : "default";
    args = (d.custom_launch_args ?? []).join(" ");
  }

  function select(id: string) {
    selectedId = id;
    cloning = false;
    confirmingDelete = false;
  }

  // Start on the active profile each time the dialog opens.
  $effect(() => {
    if (!open) return;
    untrack(() => select(profiles.activeSummary?.id ?? profiles.list[0]?.id ?? ""));
  });

  // Load the selected profile's document.
  $effect(() => {
    const id = selectedId;
    if (!open || !id) return;
    const mine = ++loadSeq;
    doc = null;
    call(commands.profileGet(id))
      .then((d) => {
        if (mine === loadSeq) apply(d);
      })
      .catch(() => {});
  });

  async function run(action: () => Promise<void>) {
    if (busy) return;
    busy = true;
    try {
      await action();
    } catch {
      // Routed to the banner or a toast by call().
    } finally {
      busy = false;
    }
  }

  const rename = () =>
    run(async () => {
      if (!selectedId) return;
      apply(await call(commands.profileRename(selectedId, name.trim())));
      toasts.info(t("profiles.manage_profiles_dialog.renamed"));
    });

  const saveSettings = () =>
    run(async () => {
      if (!selectedId || !doc) return;
      const relink = saveId !== linkedOf(doc);
      apply(
        await call(
          commands.profileUpdate(selectedId, {
            launch_method: method,
            custom_launch_args: parseArgs(args),
            // An empty id means "New slot on first launch".
            linked_save_profile_id: relink ? (saveId === NEW_SLOT ? "" : saveId) : null,
          }),
        ),
      );
      toasts.info(t("profiles.manage_profiles_dialog.saved"));
    });

  function startClone() {
    cloneName = doc ? t("profiles.manage_profiles_dialog.copy_name", { name: doc.name }) : "";
    cloning = true;
  }

  const clone = () =>
    run(async () => {
      if (!selectedId) return;
      const copy = await call(commands.profileClone(selectedId, cloneName.trim()));
      cloning = false;
      select(copy.id);
      toasts.info(t("profiles.manage_profiles_dialog.cloned"));
    });

  const remove = () =>
    run(async () => {
      if (!selectedId) return;
      await call(commands.profileDelete(selectedId));
      confirmingDelete = false;
      toasts.info(t("profiles.manage_profiles_dialog.deleted"));
      select(profiles.activeSummary?.id ?? "");
    });

  /** The save dialog opens on the Rust side; null means it was cancelled. */
  const exportPack = () =>
    run(async () => {
      if (!selectedId || !doc) return;
      const name = doc.name;
      const id = await call(commands.modpackExport(selectedId, packFiles));
      if (id === null) return;
      await jobs.track(id, { label: t("profiles.manage_profiles_dialog.exporting", { name }), success: (file) => (file ? t("profiles.manage_profiles_dialog.exported_as", { file }) : t("profiles.manage_profiles_dialog.exported")) });
    });

  const copyCode = () =>
    run(async () => {
      if (!selectedId) return;
      const { code, left_out } = await call(commands.profileExportCode(selectedId));
      shareCode = code;
      shareLeftOut = left_out;
      try {
        await navigator.clipboard.writeText(code);
        toasts.info(t("common.share_code_copied"));
        // Mods a code can't bring: say so where it can be read.
        if (left_out.length > 0) shareOpen = true;
      } catch {
        // No clipboard access: show the code so it can be copied by hand.
        shareOpen = true;
      }
    });
</script>

<!-- Two panes: the profiles on the left, the picked one's settings on the right, so the
     whole dialog fits the window. In a narrow window the panes stack. -->
<Dialog
  bind:open
  title={t("profiles.manage_profiles_dialog.manage_profiles")}
  description={t("profiles.manage_profiles_dialog.a_profile_is_a_set")}
  size="lg"
>
  <div class="wrap">
  <div class="layout">
    <ul class="list" aria-label={t("profiles.manage_profiles_dialog.profiles")}>
      {#each profiles.list as p (p.id)}
        <li>
          <button type="button" class="entry" aria-pressed={p.id === selectedId} onclick={() => select(p.id)}>
            <span class="entry-name">{p.name}</span>
            {#if p.is_builtin}
              <Badge>{t("profiles.manage_profiles_dialog.built_in")}</Badge>
            {/if}
            {#if p.is_active}
              <Badge tone="accent">{t("profiles.manage_profiles_dialog.active")}</Badge>
            {/if}
          </button>
        </li>
      {/each}
    </ul>

    {#if selected && doc}
      <section class="detail" aria-label={t("profiles.manage_profiles_dialog.profile_settings")}>
        {#if builtin}
          <p class="reason builtin">{BUILTIN_REASON}</p>
        {/if}
        <StencilHeading level={3}>{t("common.name")}</StencilHeading>
        <div class="row">
          <TextField class="grow" label={t("profiles.manage_profiles_dialog.profile_name")} bind:value={name} disabled={!canEdit} />
          <Button disabled={!canEdit || !renameDirty} onclick={rename}>{t("common.rename")}</Button>
        </div>

        <StencilHeading level={3}>{t("profiles.manage_profiles_dialog.launch")}</StencilHeading>
        <div class="pair">
          <Select label={t("profiles.manage_profiles_dialog.save_slot")} items={saveItems} bind:value={saveId} disabled={!canEdit} placeholder={t("profiles.manage_profiles_dialog.no_save_slot")} />
          <Select label={t("profiles.manage_profiles_dialog.start_the_game_with")} items={METHODS} bind:value={method} disabled={!canEdit} />
        </div>
        <TextField label={t("profiles.manage_profiles_dialog.launch_arguments")} bind:value={args} disabled={!canEdit} />
        <p class="hint">{t("profiles.manage_profiles_dialog.args_help")}</p>
        <div class="row end">
          <Button variant="primary" disabled={!canEdit || !settingsDirty} onclick={saveSettings}>{t("profiles.manage_profiles_dialog.save_settings")}</Button>
        </div>

        <StencilHeading level={3}>{t("profiles.manage_profiles_dialog.actions")}</StencilHeading>
        {#if cloning}
          <div class="row">
            <TextField class="grow" label={t("profiles.manage_profiles_dialog.name_for_the_copy")} bind:value={cloneName} />
            <Button variant="primary" disabled={!canEdit || cloneName.trim().length === 0} onclick={clone}>{t("profiles.manage_profiles_dialog.create_copy")}</Button>
            <Button variant="ghost" onclick={() => (cloning = false)}>{t("common.cancel")}</Button>
          </div>
        {:else if confirmingDelete}
          <div class="row">
            <p class="confirm">{t("profiles.manage_profiles_dialog.confirm_delete", { name: selected.name })}</p>
            <Button variant="danger" disabled={!canEdit} onclick={remove}>{t("common.delete")}</Button>
            <Button variant="ghost" onclick={() => (confirmingDelete = false)}>{t("common.keep")}</Button>
          </div>
        {:else}
          <div class="row">
            <Button disabled={!canEdit} {...{ "aria-description": builtin ? BUILTIN_REASON : undefined }} onclick={startClone}>{t("profiles.manage_profiles_dialog.clone")}</Button>
            <Button disabled={!app.startupDone || busy || builtin} onclick={copyCode}>{t("profiles.manage_profiles_dialog.copy_share_code")}</Button>
            <Button disabled={profiles.list.length < 2} onclick={() => (compareOpen = true)}>{t("profiles.manage_profiles_dialog.compare")}</Button>
            <Button disabled={!app.startupDone || busy || builtin} onclick={exportPack}>{t("profiles.manage_profiles_dialog.export_as_modpack")}</Button>
            <Button
              class="apart"
              variant="danger"
              disabled={!canEdit || isActive}
              {...{ "aria-description": builtin ? BUILTIN_REASON : isActive ? DELETE_ACTIVE_REASON : undefined }}
              onclick={() => (confirmingDelete = true)}
            >
              {t("common.delete")}
            </Button>
          </div>
          {#if !builtin}
            <Checkbox label={t("profiles.manage_profiles_dialog.put_every_mod_s_files")} bind:checked={packFiles} disabled={busy} />
            <p class="hint">
              {t("profiles.manage_profiles_dialog.without_it_mods_in_browse")}
            </p>
          {/if}
          {#if isActive && !builtin}
            <p class="reason">{DELETE_ACTIVE_REASON}</p>
          {/if}
        {/if}
      </section>
    {:else}
      <p class="reason">{t("common.loading")}</p>
    {/if}
  </div>
  </div>
</Dialog>

<ShareCodeDialog bind:open={shareOpen} mode="export" code={shareCode} leftOut={shareLeftOut} />
<CompareProfilesDialog bind:open={compareOpen} start={selectedId} />

<style>
  .wrap {
    container-type: inline-size;
  }

  .layout {
    display: grid;
    grid-template-columns: minmax(0, 13rem) minmax(0, 1fr);
    /* Stretched, so the line beside the list runs the dialog's height. */
    align-items: stretch;
    gap: var(--qm-space-5);
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    margin: 0;
    padding: 0 var(--qm-space-4) 0 0;
    border-right: 1px solid var(--qm-border);
    list-style: none;
  }

  /* Save slot and launch method side by side. */
  .pair {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--qm-space-3);
  }

  @container (max-width: 34rem) {
    .layout {
      grid-template-columns: minmax(0, 1fr);
      gap: var(--qm-space-4);
    }

    .list {
      padding-right: 0;
      border-right: 0;
    }

    .pair {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .entry {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-2);
    width: 100%;
    min-height: var(--qm-row-h);
    padding: var(--qm-space-1) var(--qm-space-3);
    border: 1px solid transparent;
    border-radius: var(--qm-radius-sm);
    background: transparent;
    color: var(--qm-text);
    font-size: var(--qm-text-13);
    text-align: left;
  }

  .entry:hover {
    background: var(--qm-raised);
  }

  .entry[aria-pressed="true"] {
    border-color: var(--qm-accent);
    background: var(--qm-raised);
  }

  .entry-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .detail {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--qm-space-2);
  }

  /* Delete stands apart from the other actions, at the row's far end. */
  .row :global(.apart) {
    margin-left: auto;
  }

  .row.end {
    justify-content: flex-end;
  }

  .row :global(.grow) {
    flex: 1;
    min-width: 0;
  }

  .hint {
    margin: calc(var(--qm-space-1) * -1) 0 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .reason,
  .confirm {
    margin: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .confirm {
    flex: 1;
    align-self: center;
    color: var(--qm-text);
    font-size: var(--qm-text-13);
  }
</style>
