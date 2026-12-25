<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import { call } from "../../lib/api";
  import { commands, type ProfileSummary } from "../../lib/bindings";
  import { IconMore, IconPlus, IconProfiles } from "../../components/icons";
  import { onOpenRequest } from "../../lib/links";
  import { IconButton, Menu, Select } from "../../components/ui";
  import { app, type Page } from "../../lib/stores/app.svelte";
  import { profiles } from "../../lib/stores/profiles.svelte";
  import { saves } from "../../lib/stores/saves.svelte";
  import { sidebar } from "../../lib/stores/sidebar.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import ManageProfilesDialog from "./ManageProfilesDialog.svelte";
  import NameDialog from "./NameDialog.svelte";
  import ModpackDialog from "./ModpackDialog.svelte";
  import ShareCodeDialog from "./ShareCodeDialog.svelte";
  import SwitchPreviewDialog from "./SwitchPreviewDialog.svelte";

  interface Props {
    /** The folded pane: one button whose menu lists the profiles. */
    small?: boolean;
  }

  let { small = false }: Props = $props();

  /** The slot the launcher links when none is named. */
  const DEFAULT_SLOT = "default";
  const VANILLA_SLOT = "vanilla";
  /** The Select's value for a slot made at the profile's first launch. */
  const NEW_SLOT = "__new_slot__";

  let previewOpen = $state(false);
  let previewId = $state<string | null>(null);
  let manageOpen = $state(false);
  let manageId = $state<string | null>(null);
  let importOpen = $state(false);
  let newOpen = $state(false);
  let modpackPath = $state<string | null>(null);
  let modpackOpen = $state(false);
  let importCode = $state("");

  // Links and modpack files opened from Windows land here, whatever screen is showing.
  $effect(() =>
    onOpenRequest((r) => {
      if (r.kind === "modpack") {
        modpackPath = r.path;
        modpackOpen = true;
      } else if (r.kind === "share_code") {
        importCode = r.code;
        importOpen = true;
      } else if (r.kind === "launch") {
        // The launcher starts the game itself; nothing to ask.
      } else if (r.kind === "page") {
        app.goTo(r.page as Page);
      } else if (r.kind === "unknown") {
        toasts.error(t("profiles.profile_picker.bad_link"), r.link);
      }
    }),
  );

  async function pickModpack() {
    let picked: string | undefined;
    try {
      [picked] = await call(
        commands.pathsPick({ folders: false, multiple: false, filter: { name: t("profiles.profile_picker.modpack_filter"), extensions: ["qmpack"] } }),
      );
    } catch {
      return;
    }
    if (!picked) return;
    modpackPath = picked;
    modpackOpen = true;
  }

  const activeName = $derived(profiles.activeSummary?.name ?? profiles.active?.name ?? "QuarterMaster");
  const notReady = $derived(app.startupDone ? undefined : t("common.after_startup"));
  /** Vanilla stands last, as the one without mods. */
  const shown = $derived([...profiles.list.filter((p) => !p.is_builtin), ...profiles.list.filter((p) => p.is_builtin)]);

  const about = (p: ProfileSummary) =>
    p.is_builtin
      ? t("profiles.profile_picker.vanilla_text")
      : p.linked_save_profile_id
        ? t("profiles.profile_picker.mods_slot", { count: p.enabled_count, slot: saves.nameFor(p.linked_save_profile_id) })
        : t("profiles.profile_picker.mods", { count: p.enabled_count });

  function choose(id: string) {
    const target = profiles.list.find((p) => p.id === id);
    if (!target) return;
    if (target.is_active) return;
    previewId = id;
    previewOpen = true;
  }

  async function createProfile(name: string) {
    const created = await call(commands.profileCreate({ name, id: null, clone_from: startWith || null, linked_save_profile_id: slot === NEW_SLOT ? null : slot || null, description: null }));
    // An empty id means "New slot on first launch"; a new profile starts on the usual one.
    if (slot === NEW_SLOT) await call(commands.profileUpdate(created.id, { launch_method: null, custom_launch_args: null, linked_save_profile_id: "" }));
    toasts.info(t("profiles.profile_picker.created", { name: created.name }));
  }

  /** A new profile starts with no mods, or as a copy of this one. */
  let startWith = $state("");
  /** Its save slot; "" is the one the launcher gives every new profile. */
  let slot = $state("");
  const starts = $derived([{ value: "", label: t("profiles.profile_picker.start_empty") }, ...profiles.list.filter((p) => !p.is_builtin).map((p) => ({ value: p.id, label: p.name }))]);
  const slots = $derived((saves.list ?? []).filter((s) => s.profile.id !== VANILLA_SLOT).map((s) => ({ value: s.profile.id, label: s.profile.name })));
  $effect(() => {
    if (!newOpen) return;
    untrack(() => {
      startWith = "";
      slot = slots.some((s) => s.value === DEFAULT_SLOT) ? DEFAULT_SLOT : (slots[0]?.value ?? "");
    });
  });

  // Picked in the search box: the same question as from the list; the profile in use opens its settings.
  $effect(() => {
    const id = sidebar.pickedProfile;
    if (!id) return;
    untrack(() => {
      sidebar.pickedProfile = null;
      if (profiles.list.find((p) => p.id === id)?.is_active) manage(id);
      else choose(id);
    });
  });

  function manage(id: string | null) {
    manageId = id;
    manageOpen = true;
  }

  const more = $derived([
    {
      label: t("profiles.profile_picker.new"),
      description: t("profiles.profile_picker.new_text"),
      separatorBefore: small,
      disabled: !app.startupDone,
      disabledReason: notReady,
      onselect: () => {
        newOpen = true;
      },
    },
    {
      label: t("profiles.profile_picker.import_pack"),
      description: t("profiles.profile_picker.import_pack_text"),
      disabled: !app.startupDone,
      disabledReason: notReady,
      onselect: () => void pickModpack(),
    },
    {
      label: t("profiles.profile_picker.import_code"),
      description: t("profiles.profile_picker.import_code_text"),
      disabled: !app.startupDone,
      disabledReason: notReady,
      onselect: () => {
        importCode = "";
        importOpen = true;
      },
    },
    {
      label: t("profiles.profile_picker.manage"),
      description: t("profiles.profile_picker.manage_text"),
      onselect: () => manage(null),
    },
  ]);
  const all = $derived([
    ...shown.map((p) => ({
      label: p.name,
      description: about(p),
      checked: p.is_active,
      disabled: !app.startupDone,
      disabledReason: notReady,
      onselect: () => choose(p.id),
    })),
    // The other set of mods is a list of its own, in the open pane.
    ...(app.settings?.workspace_mods_dir
      ? [
          {
            label: app.settings.workspace_mode ? t("components.mods_source_switch.library") : t("components.mods_source_switch.workspace"),
            description: app.settings.workspace_mode ? t("components.mods_source_switch.to_library") : t("components.mods_source_switch.to_workspace"),
            separatorBefore: true,
            onselect: () => {
              sidebar.otherOpen = true;
              sidebar.toggle();
            },
          },
        ]
      : []),
    ...more,
  ]);
</script>

{#if small}
  <Menu items={all}>
    {#snippet trigger({ props })}
      <IconButton {...props} icon={IconProfiles} label={t("profiles.profile_picker.label", { name: activeName })} data-testid="profile-picker" />
    {/snippet}
  </Menu>
{:else}
  <div class="head">
    <h2 id="qm-profiles" title={app.settings?.workspace_mods_dir ? (app.settings.workspace_mode ? t("components.mods_source_switch.using_workspace") : t("components.mods_source_switch.using_library")) : undefined}>{app.settings?.workspace_mode ? t("components.mods_source_switch.workspace") : t("common.profiles")}</h2>
    <Menu items={more} align="end">
      {#snippet trigger({ props })}
        <IconButton {...props} icon={IconPlus} label={t("profiles.profile_picker.new")} data-testid="profile-new" />
      {/snippet}
    </Menu>
  </div>
  <ul aria-labelledby="qm-profiles">
    {#each shown as p (p.id)}
      {@const slot = p.linked_save_profile_id ? saves.nameFor(p.linked_save_profile_id) : null}
      <li
        class={{ on: p.is_active }}
        oncontextmenu={(e) => {
          e.preventDefault();
          manage(p.id);
        }}
      >
        <button
          type="button"
          class="pick"
          aria-current={p.is_active ? "true" : undefined}
          disabled={!app.startupDone}
          title={notReady ?? (p.is_active && slot ? `${about(p)}\n${t("components.save_slot_chip.the_save_slot_this_profile")}` : about(p))}
          onclick={() => choose(p.id)}
        >
          <i aria-hidden="true"></i>
          <span class="words">
            <span class="name" data-testid={p.is_active ? "profile-name" : undefined}>{p.name}</span>
            {#if slot && slot !== p.name}<span class="slot">{slot}</span>{/if}
          </span>
        </button>
        <IconButton class="more" icon={IconMore} label={t("components.profile_list.settings_of", { name: p.name })} onclick={() => manage(p.id)} />
      </li>
    {/each}
  </ul>
{/if}

<SwitchPreviewDialog bind:open={previewOpen} profileId={previewId} />
<ManageProfilesDialog bind:open={manageOpen} start={manageId} />
<NameDialog
  bind:open={newOpen}
  title={t("profiles.profile_picker.new_profile")}
  label={t("profiles.profile_picker.profile_name")}
  submitLabel={t("common.create")}
  disabled={!app.startupDone}
  onsubmit={createProfile}
>
  <Select label={t("profiles.profile_picker.start_with")} items={starts} bind:value={startWith} />
  {#if slots.length > 0}<Select label={t("profiles.manage_profiles_dialog.save_slot")} items={[...slots, { value: NEW_SLOT, label: t("common.new_slot") }]} bind:value={slot} />{/if}
</NameDialog>
<ShareCodeDialog bind:open={importOpen} mode="import" code={importCode} />
<ModpackDialog bind:open={modpackOpen} path={modpackPath} />

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 var(--qm-space-2) 0 var(--qm-space-4);
    border-bottom: 1px solid var(--qm-border);
    background: var(--qm-band);
  }

  h2 {
    font-size: var(--qm-text-13);
    font-weight: 600;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    padding-right: var(--qm-space-2);
  }

  li:hover,
  li:focus-within {
    background: var(--qm-hover);
  }

  .pick {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: var(--qm-row-h);
    padding: 0 0 0 var(--qm-space-4);
    border: 0;
    background: none;
    text-align: left;
  }

  .pick:focus-visible {
    box-shadow: inset 0 0 0 2px var(--qm-text);
  }

  i {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .on i {
    background: var(--qm-text);
  }

  .on .name {
    font-weight: 600;
  }

  /* The save slot stands at the line's end, or under a name that needs the line. */
  .words {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0 var(--qm-space-2);
    min-width: 0;
    padding-block: 3px;
  }

  .name,
  .slot {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .slot {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  li > :global(.more) {
    width: calc(var(--qm-row-h) - 4px);
    height: calc(var(--qm-row-h) - 4px);
    opacity: 0;
  }

  li:hover > :global(.more),
  li > :global(.more:focus-visible) {
    opacity: 1;
  }
</style>
