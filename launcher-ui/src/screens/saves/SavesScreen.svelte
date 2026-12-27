<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Screen } from "../../components/ui";
  import { saves } from "../../lib/stores/saves.svelte";
  import SlotDetail from "./SlotDetail.svelte";
  import SlotList from "./SlotList.svelte";

  // The shell loads the slot list at startup; load it here only if that has not happened.
  $effect(() => {
    untrack(() => {
      if (saves.list === null) saves.load().catch(() => {});
    });
  });
</script>

<!-- The slots, and the picked one's page beside them. -->
<Screen title={t("saves.saves_screen.saves")} intro={t("saves.saves_screen.intro")} scroll={false}>
  <div class="saves">
    <div class="columns">
      <SlotList />
      <SlotDetail />
    </div>
  </div>
</Screen>

<style>
  .saves {
    display: flex;
    flex: 1;
    min-height: 0;
    container-type: inline-size;
  }

  .columns {
    display: grid;
    flex: 1;
    grid-template-rows: minmax(0, 1fr);
    grid-template-columns: clamp(15em, 20%, 26em) minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
  }

  /* No room beside each other: the slots on top. */
  @container (max-width: 44em) {
    .columns {
      grid-template-rows: minmax(0, 14em) minmax(0, 1fr);
      grid-template-columns: minmax(0, 1fr);
    }

    .columns > :global(.slots) {
      border-right: 0;
      border-bottom: 1px solid var(--qm-border);
    }
  }
</style>
