<script lang="ts">
  // What a drawing shows: its background, and what the view adds.
  import { IconChevronDown } from "../../components/icons";
  import { Button, Menu, type MenuItem } from "../../components/ui";
  import { t } from "../../lib/i18n.svelte";
  import type { Ground } from "../../lib/stores/sprites.svelte";

  let { ground = $bindable(), items = [] }: { ground: Ground; items?: MenuItem[] } = $props();

  const grounds: [Ground, string][] = $derived([
    ["checker", t("modengine.structures_view.ground_checks")],
    ["dark", t("modengine.structures_view.ground_dark")],
    ["light", t("modengine.structures_view.ground_light")],
  ]);
</script>

<Menu keepOpen items={[...items, { label: t("modengine.structures_view.background"), items: grounds.map(([g, label]) => ({ label, checked: ground === g, onselect: () => (ground = g) })) }]}>
  {#snippet trigger({ props })}<Button {...props} size="sm" variant="ghost">{t("modengine.maps_view.view")} <IconChevronDown /></Button>{/snippet}
</Menu>
