<script lang="ts">
  import { Tooltip as BitsTooltip } from "bits-ui";
  import { IconLock } from "../../../src/components/icons";
  import { Button, Dialog, IconButton, Menu, Tabs, Tooltip } from "../../../src/components/ui";

  interface Props {
    onselect?: (name: string) => void;
    onsubmit?: () => void;
  }

  let { onselect, onsubmit }: Props = $props();

  let open = $state(false);
  let tab = $state("one");
</script>

<BitsTooltip.Provider>
<button type="button" onclick={() => (open = true)}>Open dialog</button>
<Dialog bind:open title="Rename profile" description="Pick a new name.">
  <input aria-label="Profile name" />
  {#snippet footer()}
    <Button onclick={onsubmit}>Save</Button>
    <Button onclick={() => (open = false)}>Cancel</Button>
  {/snippet}
</Dialog>

<Menu
  items={[
    { label: "Rename", onselect: () => onselect?.("rename") },
    { label: "Duplicate", onselect: () => onselect?.("duplicate"), disabled: true, disabledReason: "Not available yet" },
    { label: "Delete", onselect: () => onselect?.("delete"), danger: true },
  ]}
>
  {#snippet trigger({ props })}
    <button type="button" {...props}>Actions</button>
  {/snippet}
</Menu>

<Menu
  items={[
    { label: "Alpha", description: "First choice", checked: true, onselect: () => onselect?.("alpha") },
    { label: "Beta", checked: false, separatorBefore: true, onselect: () => onselect?.("beta") },
  ]}
>
  {#snippet trigger({ props })}
    <button type="button" {...props}>Choices</button>
  {/snippet}
</Menu>

<Tooltip text="Helpful hint">
  {#snippet children({ props })}
    <button type="button" {...props}>Hover target</button>
  {/snippet}
</Tooltip>

<Tabs
  bind:value={tab}
  tabs={[
    { value: "one", label: "First" },
    { value: "two", label: "Second" },
  ]}
>
  {#snippet content(value)}
    <p>Panel {value}</p>
  {/snippet}
</Tabs>

<Menu items={[{ label: "Lock", onselect: () => onselect?.("lock") }]}>
  {#snippet trigger({ props })}
    <IconButton icon={IconLock} label="More actions" {...props} />
  {/snippet}
</Menu>

<output data-testid="tab">{tab}</output>
<output data-testid="open">{open}</output>
</BitsTooltip.Provider>
