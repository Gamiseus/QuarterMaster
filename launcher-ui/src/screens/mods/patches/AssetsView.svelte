<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Badge, Button, Callout, Dialog, EmptyState, Select, Skeleton } from "../../../components/ui";
  import { call, errorText } from "../../../lib/api";
  import { commands, type AssetChoicePreview, type AssetGroup, type AssetLedger, type AssetSlot, type FactionSideChoice } from "../../../lib/bindings";
  import { VANILLA, choiceDraft, groupChosenBy, groupSummary, groupTitle, groupWinner, previewLines, slotSources, sourceName, winnerItems } from "../../../lib/patches/assets";
  import FileViewDialog, { type ViewSource } from "../../../components/FileViewDialog.svelte";
  import { fixes } from "../../../lib/stores/fixes.svelte";
  import { loadOrder } from "../../../lib/stores/loadorder.svelte";

  interface Props {
    modNames: Record<string, string>;
    canMutate: boolean;
  }

  let { modNames, canMutate }: Props = $props();

  type Load<T> = { status: "loading" } | { status: "ready"; data: T } | { status: "error"; message: string };
  let ledger = $state<Load<AssetLedger>>({ status: "loading" });
  let factions = $state<FactionSideChoice[]>([]);
  let seq = 0;
  /** Groups whose files are listed. */
  let open = $state<Record<string, boolean>>({});

  /** A choice waiting for Apply. */
  let pending = $state<{ key: string; title: string; winner: string; preview: Load<AssetChoicePreview> } | null>(null);
  let confirmOpen = $state(false);
  let busy = $state(false);
  let previewSeq = 0;
  /** Remounts the pickers after a cancelled change, so they show the choice in use again. */
  let pickKey = $state(0);

  const modName = (id: string) => modNames[id] ?? id;
  const message = (e: unknown) => (errorText(e));

  async function load() {
    const mine = ++seq;
    try {
      const [l, f] = await Promise.all([
        call(commands.assetsLedger(), { expect: ["conflict"] }),
        call(commands.factionChoices(), { expect: ["conflict"] }),
      ]);
      if (mine !== seq) return;
      ledger = l.status === "ready" ? { status: "ready", data: l.data } : { status: "loading" };
      factions = f.status === "ready" ? f.data : [];
    } catch (e) {
      if (mine === seq) ledger = { status: "error", message: message(e) };
    }
  }

  // Reload with every new simulation (a mod change, a new choice).
  $effect(() => {
    if (loadOrder.simulation.status === "ready") void load();
  });

  async function preview(key: string, winner: string) {
    const mine = ++previewSeq;
    if (pending) pending.preview = { status: "loading" };
    try {
      const data = await call(commands.assetChoicePreview(key, winner), { expect: ["conflict", "invalid_input", "not_found"] });
      if (mine === previewSeq && pending) pending.preview = { status: "ready", data };
    } catch (e) {
      if (mine === previewSeq && pending) pending.preview = { status: "error", message: message(e) };
    }
  }

  function pick(key: string, title: string, current: string, winner: string) {
    if (!canMutate || winner === current) return;
    pending = { key, title, winner, preview: { status: "loading" } };
    confirmOpen = true;
    if (winner !== "") void preview(key, winner);
  }

  async function apply() {
    if (!pending || busy) return;
    busy = true;
    try {
      if (pending.winner === "") {
        // Back to "last loaded wins": the choice's fix is undone.
        await call(commands.assetChoiceClear(pending.key));
        await fixes.load().catch(() => {});
      } else {
        await fixes.create(choiceDraft(pending.key, pending.winner));
      }
      confirmOpen = false;
    } catch {
      // call() showed the error.
    } finally {
      busy = false;
    }
  }

  // A closed dialog leaves the pickers on the choice in use.
  $effect(() => {
    if (!confirmOpen) untrack(() => pickKey++);
  });

  async function pickFaction(side: FactionSideChoice, id: string) {
    if (!canMutate || busy) return;
    busy = true;
    try {
      await call(commands.factionPickSet(side.side, id === "" ? null : id));
      await load();
    } catch {
      // call() showed the error.
    } finally {
      busy = false;
      pickKey++;
    }
  }

  const slotTitle = (s: AssetSlot) => `${s.name} (${s.key})`;

  /** The game's file and each mod's file for a slot, to look at or listen to side by side. */
  let viewOpen = $state(false);
  let viewTitle = $state("");
  let viewFiles = $state<ViewSource[]>([]);
  function view(s: AssetSlot) {
    viewTitle = s.name;
    viewFiles = [
      ...(s.game ? [{ source: VANILLA, path: s.game.path, label: t("mods.common.game_file") }] : []),
      ...s.claims.map((c) => ({ source: c.source, path: c.file, label: sourceName(c.source, modName) })),
    ];
    viewOpen = true;
  }
  const sources = (g: AssetGroup) => g.claimants.map((c) => c.source);
  // The service names the sides in English ("Allies", "Germans").
  const sideName = (side: { side: string; label: string }) =>
    side.side === "allied" ? t("impact.allies") : side.side === "axis" ? t("impact.germans") : side.label;
</script>

<div class="assets-view" data-testid="assets-view">
  {#each factions as side (side.side)}
    <section class="card" aria-label={t("mods.assets_view.faction_for", { side: sideName(side) })} data-testid="faction-picker">
      <h4>{t("mods.assets_view.factions_replace", { count: side.candidates.length, side: sideName(side) })}</h4>
      <p class="qm-muted">
        {t("mods.assets_view.only_one_can_run_without")}
      </p>
      {#key pickKey}
        <Select
          label={t("mods.assets_view.faction_for", { side: sideName(side) })}
          items={[
            { value: "", label: t("mods.assets_view.highest_priority") },
            ...side.candidates.map((c) => ({ value: c.faction_id, label: t("mods.assets_view.faction_of", { name: c.name, mod: modName(c.mod_id) }) })),
          ]}
          bind:value={() => side.picked ?? "", (v) => void pickFaction(side, v)}
          disabled={!canMutate || busy}
        />
      {/key}
      <p class="now">
        {t("mods.assets_view.runs_now", { name: side.candidates.find((c) => c.faction_id === side.active)?.name ?? t("mods.assets_view.none") })}
      </p>
    </section>
  {/each}

  {#if ledger.status === "loading"}
    <div aria-busy="true" aria-label={t("mods.assets_view.loading_overlapping_files")}><Skeleton lines={4} /></div>
  {:else if ledger.status === "error"}
    <Callout tone="danger" title={t("mods.assets_view.could_not_load_the_overlapping")}>
      {qm(ledger.message)}
      {#snippet action()}<Button size="sm" onclick={() => load()}>{t("common.retry")}</Button>{/snippet}
    </Callout>
  {:else if ledger.data.groups.length === 0}
    <EmptyState
      title={t("mods.assets_view.no_overlapping_files")}
      body={t("mods.assets_view.empty_text")}
    />
  {:else}
    <p class="qm-muted intro">
      {t("mods.assets_view.sounds_images_and_fonts_that")}
    </p>
    {#if !ledger.data.has_game_files}
      <Callout tone="warn" title={t("mods.assets_view.the_game_s_file_list")}>
        {t("mods.assets_view.only_files_that_two_mods")}
      </Callout>
    {/if}
    {#each ledger.data.groups as g (g.key)}
      {@const winner = groupWinner(g)}
      <section class="card" aria-label={groupTitle(g)} data-testid="asset-group">
        <div class="head">
          <div class="title">
            <h4>{groupTitle(g)}</h4>
            <p class="qm-muted">{groupSummary(g, modName)}</p>
          </div>
          {#key pickKey}
            <Select
              label={t("mods.assets_view.winner_for", { name: groupTitle(g) })}
              hideLabel
              items={winnerItems(sources(g), g.slots.some((s) => s.game), modName)}
              bind:value={() => g.choice ?? "", (v) => pick(g.key, groupTitle(g), g.choice ?? "", v)}
              disabled={!canMutate}
              class="winner"
            />
          {/key}
        </div>
        <p class="now">
          {#if winner}
            {@const by = groupChosenBy(g)}
            {g.choice ? t("mods.assets_view.used_now_yours", { source: sourceName(winner, modName) }) : by ? t("mods.assets_view.used_now_by", { source: sourceName(winner, modName), mod: modName(by) }) : t("mods.assets_view.used_now", { source: sourceName(winner, modName) })}
          {:else}
            {t("mods.assets_view.used_now_mix")}
          {/if}
        </p>
        {#each g.notes as n (n.code + n.text)}
          <p class="note" role="note">{qm(n.text)}</p>
        {/each}
        <Button size="sm" variant="ghost" aria-expanded={open[g.key] ?? false} onclick={() => (open[g.key] = !(open[g.key] ?? false))}>
          {(open[g.key] ?? false) ? t("mods.assets_view.hide_files", { count: g.slots.length }) : t("mods.assets_view.show_files", { count: g.slots.length })}
        </Button>
        {#if open[g.key]}
          <ul class="slots">
            {#each g.slots as s (s.key)}
              <li data-testid="asset-slot">
                <div class="slot-row">
                  <span class="name">{s.name}</span>
                  <Badge tone={s.winner === VANILLA ? "neutral" : "info"} icon={false}>{sourceName(s.winner, modName)}</Badge>
                  <span class="qm-muted from">{slotSources(s, modName)}</span>
                  {#if s.chosen_by}
                    <span class="qm-muted from" data-testid="asset-chosen-by">{t("mods.assets_view.chosen_by", { mod: modName(s.chosen_by) })}</span>
                  {/if}
                  <Button size="sm" variant="ghost" aria-label={t("mods.assets_view.view_label", { name: s.name })} onclick={() => view(s)}>{t("common.view")}</Button>
                  {#if s.claims.length > 1 || s.choice}
                    {#key pickKey}
                      <Select
                        label={t("mods.assets_view.winner_for", { name: slotTitle(s) })}
                        hideLabel
                        items={[
                          { value: "", label: g.choice ? t("mods.assets_view.as_group") : t("mods.assets_view.last_wins") },
                          ...winnerItems(s.claims.map((c) => c.source), Boolean(s.game), modName).slice(1),
                        ]}
                        bind:value={() => s.choice ?? "", (v) => pick(s.key, s.name, s.choice ?? "", v)}
                        disabled={!canMutate}
                        class="winner small"
                      />
                    {/key}
                  {/if}
                </div>
                {#each s.notes as n (n.code + n.text)}
                  <p class="note" role="note">{qm(n.text)}</p>
                {/each}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/each}
  {/if}
</div>

{#if pending}
  {@const p = pending}
  <Dialog
    bind:open={confirmOpen}
    title={p.winner === "" ? t("mods.assets_view.stop_title", { name: p.title }) : t("mods.assets_view.use_title", { source: sourceName(p.winner, modName).replace(/^The /, "the "), name: p.title })}
    description={p.winner === "" ? t("mods.assets_view.stop_text") : t("mods.assets_view.use_text")}
    initialFocus="content"
    dismissible={!busy}
  >
    {#if p.winner !== ""}
      {#if p.preview.status === "loading"}
        <div aria-busy="true" aria-label={t("mods.assets_view.checking_what_changes")}><Skeleton lines={3} /></div>
      {:else if p.preview.status === "error"}
        <Callout tone="danger" title={t("mods.assets_view.could_not_check_what_this")}>
          {qm(p.preview.message)}
          {#snippet action()}<Button size="sm" onclick={() => preview(p.key, p.winner)}>{t("mods.assets_view.check_again")}</Button>{/snippet}
        </Callout>
      {:else}
        <ul class="changes" data-testid="asset-choice-changes">
          {#each previewLines(p.preview.data, modName) as line (line)}<li>{line}</li>{/each}
        </ul>
      {/if}
    {/if}
    {#snippet footer()}
      <Button disabled={busy} onclick={() => (confirmOpen = false)}>{t("common.cancel")}</Button>
      <Button
        variant="primary"
        disabled={busy || (p.winner !== "" && p.preview.status !== "ready")}
        aria-busy={busy}
        onclick={apply}
      >
        {p.winner === "" ? t("mods.assets_view.stop") : t("mods.assets_view.use")}
      </Button>
    {/snippet}
  </Dialog>
{/if}

<FileViewDialog bind:open={viewOpen} title={viewTitle} files={viewFiles} />

<style>
  .assets-view {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  p,
  h4 {
    margin: 0;
  }

  h4 {
    font-size: var(--qm-text-13);
    font-weight: 600;
  }

  .intro,
  .now,
  .note,
  .card .qm-muted {
    font-size: var(--qm-text-12);
  }

  .card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--qm-space-2);
    padding: var(--qm-space-3);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-md);
    background: var(--qm-surface-1);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--qm-space-3);
    width: 100%;
  }

  .title {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .note {
    color: var(--qm-text-muted);
  }

  .slots {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    width: 100%;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .slot-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .name {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .from {
    flex: 1;
    min-width: 8rem;
  }

  .changes {
    margin: 0;
    padding: 0 0 0 var(--qm-space-4);
  }
</style>
