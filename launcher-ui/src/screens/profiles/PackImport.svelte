<script module lang="ts">
  /** The slot choice for "a new slot on first launch". */
  export const NEW_SLOT = "__new_slot__";
</script>

<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import type { ModpackPreview } from "../../lib/bindings";
  import { Badge, Select, TextField } from "../../components/ui";
  import { saves } from "../../lib/stores/saves.svelte";

  interface Props {
    preview: ModpackPreview;
    name: string;
    slot: string;
    /** What the list is called for screen readers. */
    listLabel: string;
  }

  let { preview, name = $bindable(), slot = $bindable(), listLabel }: Props = $props();

  // A fresh slot by default; the Vanilla slot belongs to the Vanilla profile and is never offered.
  const slotItems = $derived([
    { value: NEW_SLOT, label: t("common.new_slot") },
    ...(saves.list ?? []).filter((s) => !s.profile.builtin && s.profile.id !== "vanilla").map((s) => ({ value: s.profile.id, label: s.profile.name })),
  ]);
  const missing = $derived(preview.mods.filter((m) => m.source === "missing").length);
  const downloads = $derived(preview.mods.filter((m) => m.source === "download").length);
</script>

<div class="form">
  {#if preview.description}<p class="qm-muted desc">{preview.description}</p>{/if}
  <TextField label={t("profiles.pack_import.profile_name")} bind:value={name} />
  <Select label={t("profiles.pack_import.save_slot")} items={slotItems} bind:value={slot} />
</div>
<ul class="mods" aria-label={listLabel}>
  {#each preview.mods as m (m.id)}
    <li>
      <span class="name" title={m.name || m.id}>{m.name || m.id}</span>
      <span class="qm-muted version">{m.other_version ?? m.version}</span>
      {#if m.source === "installed"}
        <Badge tone="ok">{t("profiles.pack_import.installed")}</Badge>
      {:else if m.source === "bundled"}
        <Badge tone="info">{t("profiles.pack_import.in_the_pack")}</Badge>
      {:else if m.source === "download"}
        <Badge tone="info">{t("profiles.pack_import.download")}</Badge>
      {:else}
        <Badge tone="warn">{t("profiles.pack_import.missing")}</Badge>
      {/if}
    </li>
  {/each}
</ul>
{#each preview.mods.filter((m) => m.other_version) as m (m.id)}
  <p class="qm-muted note">
    {t("profiles.pack_import.other_version", { name: m.name || m.id, other: m.other_version, version: m.version })}
  </p>
{/each}
{#each preview.mods.filter((m) => m.skipped) as m (m.id)}
  <p class="note skipped">{t("profiles.pack_import.skipped", { name: m.name || m.id, reason: qm(m.skipped) })}</p>
{/each}
{#if downloads > 0}
  <p class="qm-muted note">
    {t("profiles.pack_import.downloads", { count: downloads })}
  </p>
{/if}
{#if missing > 0}
  <p class="qm-muted note">
    {t("profiles.pack_import.missing_mods", { count: missing })}
  </p>
{/if}

<style>
  .form {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--qm-space-3);
    margin-bottom: var(--qm-space-4);
  }

  .desc {
    grid-column: 1 / -1;
    margin: 0;
  }

  .mods {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--qm-text-13);
  }

  .mods li {
    display: grid;
    /* Fixed columns, so the versions and badges line up from row to row. */
    grid-template-columns: minmax(0, 1fr) 10ch 7.5rem;
    gap: var(--qm-space-3);
    align-items: center;
    padding: var(--qm-space-2) 0;
    border-bottom: 1px solid var(--qm-border);
  }

  .mods li > :global(.badge) {
    justify-self: end;
  }

  .mods li:last-child {
    border-bottom: 0;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .version {
    justify-self: end;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .note {
    margin: var(--qm-space-3) 0 0;
    font-size: var(--qm-text-13);
  }

  /* Not muted: the game would leave this mod out. */
  .skipped {
    color: var(--qm-warn);
  }
</style>
