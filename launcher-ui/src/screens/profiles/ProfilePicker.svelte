<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { call } from "../../lib/api";
  import { commands } from "../../lib/bindings";
  import { IconChevronDown } from "../../components/icons";
  import { onOpenRequest } from "../../lib/links";
  import { Menu, mergeProps } from "../../components/ui";
  import { app } from "../../lib/stores/app.svelte";
  import { prelaunch } from "../../lib/stores/prelaunch.svelte";
  import { profiles } from "../../lib/stores/profiles.svelte";
  import { saves } from "../../lib/stores/saves.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import ManageProfilesDialog from "./ManageProfilesDialog.svelte";
  import NameDialog from "./NameDialog.svelte";
  import ModpackDialog from "./ModpackDialog.svelte";
  import ShareCodeDialog from "./ShareCodeDialog.svelte";
  import SwitchPreviewDialog from "./SwitchPreviewDialog.svelte";

  let previewOpen = $state(false);
  let previewId = $state<string | null>(null);
  let manageOpen = $state(false);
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
      } else {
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

  const activeName = $derived(profiles.activeSummary?.name ?? profiles.active?.name ?? null);
  const label = $derived(activeName ?? "QuarterMaster");
  const vanilla = $derived(profiles.list.find((p) => p.is_builtin) ?? null);
  const notReady = $derived(t("common.after_startup"));

  function choose(id: string) {
    const target = profiles.list.find((p) => p.id === id);
    if (!target) return;
    if (target.is_active) return;
    previewId = id;
    previewOpen = true;
  }

  async function createProfile(name: string) {
    const created = await call(commands.profileCreate({ name, id: null, clone_from: null, linked_save_profile_id: null, description: null }));
    toasts.info(t("profiles.profile_picker.created", { name: created.name }));
  }

  const items = $derived([
    ...profiles.list.filter((p) => !p.is_builtin).map((p) => ({
      label: p.name,
      description: p.linked_save_profile_id
        ? t("profiles.profile_picker.mods_slot", { count: p.enabled_count, slot: saves.nameFor(p.linked_save_profile_id) })
        : t("profiles.profile_picker.mods", { count: p.enabled_count }),
      checked: p.is_active,
      disabled: !app.startupDone,
      disabledReason: app.startupDone ? undefined : notReady,
      onselect: () => choose(p.id),
    })),
    {
      label: t("common.vanilla"),
      description: t("profiles.profile_picker.vanilla_text"),
      checked: vanilla?.is_active ?? false,
      separatorBefore: true,
      disabled: !app.startupDone || vanilla === null,
      disabledReason: app.startupDone ? undefined : notReady,
      onselect: () => {
        if (vanilla) choose(vanilla.id);
      },
    },
    {
      label: t("profiles.profile_picker.new"),
      description: t("profiles.profile_picker.new_text"),
      separatorBefore: true,
      disabled: !app.startupDone,
      disabledReason: app.startupDone ? undefined : notReady,
      onselect: () => {
        newOpen = true;
      },
    },
    {
      label: t("profiles.profile_picker.manage"),
      description: t("profiles.profile_picker.manage_text"),
      onselect: () => {
        manageOpen = true;
      },
    },
    {
      label: t("profiles.profile_picker.import_pack"),
      description: t("profiles.profile_picker.import_pack_text"),
      disabled: !app.startupDone,
      disabledReason: app.startupDone ? undefined : notReady,
      onselect: () => void pickModpack(),
    },
    {
      label: t("profiles.profile_picker.import_code"),
      description: t("profiles.profile_picker.import_code_text"),
      disabled: !app.startupDone,
      disabledReason: app.startupDone ? undefined : notReady,
      onselect: () => {
        importCode = "";
        importOpen = true;
      },
    },
  ]);
</script>

<Menu {items}>
  {#snippet trigger({ props })}
    <button type="button" class="picker" aria-label={t("profiles.profile_picker.label", { name: label })} {...mergeProps(props, { "data-testid": "profile-picker" })}>
      <span class="name" data-testid="profile-name">{label}</span>
      <IconChevronDown />
    </button>
  {/snippet}
</Menu>

<SwitchPreviewDialog bind:open={previewOpen} profileId={previewId} />
<ManageProfilesDialog bind:open={manageOpen} />
<NameDialog
  bind:open={newOpen}
  title={t("profiles.profile_picker.new_profile")}
  label={t("profiles.profile_picker.profile_name")}
  submitLabel={t("common.create")}
  disabled={!app.startupDone}
  onsubmit={createProfile}
/>
<ShareCodeDialog bind:open={importOpen} mode="import" code={importCode} />
<ModpackDialog bind:open={modpackOpen} path={modpackPath} />

<style>
  .picker {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-2);
    max-width: var(--qm-detail-w);
    min-height: var(--qm-row-h);
    padding: var(--qm-space-1) var(--qm-space-3);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
    color: var(--qm-text);
    font-size: var(--qm-text-13);
    font-weight: 600;
    transition: border-color var(--qm-dur-fast) var(--qm-ease);
  }

  .picker:hover {
    border-color: var(--qm-accent);
  }

  .picker :global(.qm-icon) {
    flex: none;
    width: var(--qm-text-12);
    height: var(--qm-text-12);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
