<script lang="ts" module>
  import type { ThingKind } from "../../lib/bindings";

  /** One drawing for each kind of thing, in the same line as the other icons. */
  const PATHS: Partial<Record<ThingKind | "plugin", string>> = {
    plugin: "M3 5.500h3a1.700 1.700 0 1 1 3.400 0H13v3.200a1.700 1.700 0 1 0 0 3.300v2H3z",
    mod: "M2.500 3.500h11v9h-11zM5 6.500h6M5 9.500h3.500",
    soldier: "M2.500 10a5.500 5.500 0 0 1 11 0M1.500 10h13M5 10v1.500a3 3 0 0 0 6 0V10",
    weapon: "M1.500 7h11l2-1M4 7l-1.500 4M7 7v3M10 7V5.500",
    weapon_kind: "M1.500 6h9l2-1M4 6l-1.500 4M12 12.500a1.500 1.500 0 1 0 0-3 1.500 1.500 0 0 0 0 3M12 8.500v1M12 12.500v1M9.500 11h1M13.500 11h1",
    launcher: "M2 12 11 3l2 2-9 9zM9 5l2 2M5 9l-2-1",
    vehicle: "M2 9.500h12l-1.500 3h-9zM4.500 9.500V7h5v2.500M9.500 8h5",
    ordnance: "M8 1.500c2 2 2.500 4 2.500 6V12h-5V7.500c0-2 .5-4 2.500-6M5.500 12 4 14.500M10.500 12l1.500 2.500",
    explosion: "M8 1.500 9.500 5l3.500-1.500L11.500 7l3 2-3.500.500.500 4L8 11l-3.500 2.500.500-4L1.500 9l3-2L3 3.500 6.500 5z",
    class: "M3 5l5-3 5 3M3 9l5-3 5 3M3 13l5-3 5 3",
    skill: "M9 1.500 3.500 9H8l-1 5.500L12.500 7H8z",
    ability: "M8 2l1.800 3.900 4.200.500-3.100 2.900.800 4.200L8 11.400l-3.700 2.100.800-4.200L2 6.400l4.200-.500z",
    perk: "M5 9.500 3.500 14 8 12l4.500 2L11 9.500M8 10.500a4 4 0 1 0 0-8 4 4 0 0 0 0 8",
    buff: "M8 1.500l5 2v4c0 3-2 5.500-5 7-3-1.500-5-4-5-7v-4zM8 5.500v5M5.500 8h5",
    resource: "M4 4.500h8v9H4zM6.500 4.500v-2h3v2M6 8h4",
    pool: "M2.500 5.500 8 3l5.500 2.500v6L8 14l-5.500-2.500zM2.500 5.500 8 8l5.500-2.500M8 8v6",
    standard_issue: "M4 2.500h8v11H4zM6.500 2.500v-1h3v1M6 7h4M6 10h4",
    condition: "M4.500 10.500a3 3 0 0 1 .3-6 3.800 3.800 0 0 1 7 1.300 2.400 2.400 0 0 1-.300 4.700zM5.500 12.500l-.700 1.500M8.500 12.500 7.800 14M11.500 12.500l-.700 1.500",
    wave: "M2 4.500h8M7.500 2l2.500 2.500L7.500 7M5 11.500h8.500M11 9l2.500 2.500L11 14",
    civilians: "M8 7a2.500 2.500 0 1 0 0-5 2.500 2.500 0 0 0 0 5M3 14c0-3 2-5 5-5s5 2 5 5",
    formation: "M8 2.250l1.250 1.250l-1.250 1.250l-1.250-1.250zM4.500 6.250l1.250 1.250l-1.250 1.250l-1.250-1.250zM11.500 6.250l1.250 1.250l-1.250 1.250l-1.250-1.250zM2.500 10.750l1.250 1.250l-1.250 1.250l-1.250-1.250zM13.500 10.750l1.250 1.250l-1.250 1.250l-1.250-1.250z",
    map_type: "M2 4l4-1.500 4 1.500 4-1.500v9.500L10 13.500 6 12l-4 1.500zM6 2.500V12M10 4v9.500",
    structure: "M2 8l6-5.500L14 8M3.500 7v6.500h9V7M6.500 13.500V9.500h3v4",
    spawn_zone: "M8 14.500C5 11 3.500 8.500 3.500 6.300a4.500 4.500 0 0 1 9 0c0 2.200-1.500 4.700-4.500 8.200M8 8a1.700 1.700 0 1 0 0-3.400A1.700 1.700 0 0 0 8 8",
    campaign: "M2.500 3.500h11v10h-11zM2.500 6.500h11M5.500 2v3M10.500 2v3",
    game_mode: "M4 14.500V2M4 3h8.500L10.500 6l2 3H4",
    scene: "M2 3.500h12v9H2zM5 3.500v9M11 3.500v9M2 8h3M11 8h3",
    hud: "M2 3h12v10H2zM4 11h3M4 9h5M10.500 5h1.500",
    sprite: "M2 3h12v10H2zM2 11l3.500-3.500L8 10l2.500-2.500L14 11M10 6h.01",
    particle: "M8 2v3M8 11v3M2 8h3M11 8h3M4 4l1.500 1.500M10.500 10.500 12 12M4 12l1.500-1.500M10.500 5.500 12 4",
    sound: "M2.500 6v4H5l3.500 3V3L5 6zM11 5.500a3.500 3.500 0 0 1 0 5M12.800 3.500a6.300 6.300 0 0 1 0 9",
    text: "M3 4V2.500h10V4M8 2.500v11M6 13.500h4",
    patch: "M4 2h5l3.500 3.500V14H4zM6 7.500h4.500M8.200 5.300v4.500M6 11.800h4.500",
    option: "M2 5h6M11 5h3M9.500 6.500a1.500 1.500 0 1 0 0-3 1.500 1.500 0 0 0 0 3M2 11h2.500M7.500 11H14M6 12.500a1.500 1.500 0 1 0 0-3 1.500 1.500 0 0 0 0 3",
    code: "M5.500 4.500 2 8l3.500 3.500M10.500 4.500 14 8l-3.500 3.500M9 3 7 13",
  };
</script>
<script lang="ts">
  import { groupOf } from "../../lib/engine/things";

  let { kind }: { kind: ThingKind | "plugin" } = $props();
</script>

<svg class="qm-icon" viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">
  <path d={PATHS[kind] ?? (kind === "plugin" ? undefined : PATHS[groupOf(kind)]) ?? PATHS.mod} />
</svg>
