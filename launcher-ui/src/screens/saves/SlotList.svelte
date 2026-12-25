<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { tick } from "svelte";
  import { IconLock, IconPlus } from "../../components/icons";
  import { Badge, Button, Skeleton } from "../../components/ui";
  import { formatTimestamp } from "../../lib/saves/format";
  import { slotTags, tagText } from "../../lib/saves/tags";
  import { app } from "../../lib/stores/app.svelte";
  import { saves } from "../../lib/stores/saves.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import NameDialog from "../profiles/NameDialog.svelte";

  let box = $state<HTMLElement | null>(null);
  let newOpen = $state(false);

  const list = $derived(saves.list ?? []);
  const current = $derived(saves.current);

  // Keep the picked slot in view.
  $effect(() => {
    const id = current;
    if (!box || !id) return;
    void tick().then(() => row(id)?.scrollIntoView?.({ block: "nearest" }));
  });

  const row = (id: string) => box?.querySelector<HTMLElement>(`[data-slot="${CSS.escape(id)}"]`);

  function pick(id: string, focus = false) {
    saves.selected = id;
    if (focus) void tick().then(() => row(id)?.focus());
  }

  function onkeydown(e: KeyboardEvent) {
    const i = list.findIndex((s) => s.profile.id === current);
    let next = -1;
    if (e.key === "ArrowDown") next = Math.min(list.length - 1, i + 1);
    else if (e.key === "ArrowUp") next = Math.max(0, i - 1);
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = list.length - 1;
    if (next < 0 || next === i) return;
    e.preventDefault();
    pick(list[next].profile.id, true);
  }

  async function create(name: string) {
    await saves.create(name);
    toasts.info(t("profiles.profile_picker.created", { name }));
  }
</script>

<div class="slots">
  {#if saves.list === null}
    <div class="loading" aria-busy="true" aria-label={t("saves.slot_strip.loading_save_slots")}><Skeleton lines={4} /></div>
  {:else}
    <!-- svelte-ignore a11y_interactive_supports_focus (the options carry the roving tab stop) -->
    <div class="list" bind:this={box} role="listbox" aria-label={t("saves.slot_strip.save_slots")} tabindex="-1" {onkeydown}>
      {#each list as slot (slot.profile.id)}
        {@const id = slot.profile.id}
        {@const selected = current === id}
        <div
          role="option"
          class={["slot", { selected }]}
          aria-selected={selected}
          tabindex={selected ? 0 : -1}
          data-slot={id}
          onclick={() => pick(id)}
          onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), pick(id))}
        >
          <span class="name">{slot.profile.name}</span>
          <span class="tags">
            {#if slot.is_active}<Badge tone="accent">{t("saves.slot_strip.active")}</Badge>{/if}
            {#each slotTags(slot.profile) as tag (tag.label)}
              <Badge tone={tag.tone} icon={false}
                >{#if tag.label === "Locked"}<IconLock class="lock" />{/if}{tagText(tag.label)}</Badge
              >
            {/each}
          </span>
          <span class="qm-muted when">
            {slot.profile.last_played_at
              ? t("saves.slot_strip.played", { when: formatTimestamp(slot.profile.last_played_at) })
              : t("saves.slot_strip.created", { when: formatTimestamp(slot.profile.created_at) })}
          </span>
        </div>
      {/each}
    </div>
  {/if}
  <div class="foot">
    <Button size="sm" disabled={!app.startupDone} onclick={() => (newOpen = true)}><IconPlus />{t("saves.slot_strip.new_slot")}</Button>
  </div>
</div>

<NameDialog
  bind:open={newOpen}
  title={t("saves.slot_strip.new_save_slot")}
  label={t("saves.slot_strip.slot_name")}
  submitLabel={t("common.create")}
  description={t("saves.slot_strip.an_empty_slot_the_game")}
  disabled={!app.startupDone}
  onsubmit={create}
/>

<style>
  .slots {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-right: 1px solid var(--qm-border);
  }

  .loading {
    flex: 1;
    padding: var(--qm-space-3) var(--qm-space-4);
  }

  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .slot {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 7px var(--qm-space-3) 7px var(--qm-space-4);
    border-bottom: 1px solid var(--qm-border);
  }

  .slot:hover {
    background: var(--qm-hover);
  }

  .slot.selected {
    background: var(--qm-raised);
  }

  .slot:focus-visible {
    outline: none;
    box-shadow: inset var(--qm-focus-ring);
  }

  .name {
    font-size: var(--qm-text-13);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--qm-space-2);
  }

  .tags :global(.lock) {
    width: 1em;
    height: 1em;
  }

  .when {
    font-size: var(--qm-text-12);
  }

  .foot {
    flex: none;
    padding: var(--qm-space-1) var(--qm-space-4);
    border-top: 1px solid var(--qm-border);
  }
</style>
