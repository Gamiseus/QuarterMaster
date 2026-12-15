<script lang="ts">
  import { Tooltip as BitsTooltip } from "bits-ui";
  import { ConfirmDialog, ProgressBar, RadioGroup } from "../../../src/components/ui";

  interface Props {
    onconfirm?: () => unknown | Promise<unknown>;
    danger?: boolean;
    progress?: number;
  }

  let { onconfirm = () => {}, danger, progress = 0.42 }: Props = $props();

  let confirmOpen = $state(false);
  let mode = $state<"copy" | "link" | "move">("copy");
</script>

<BitsTooltip.Provider>
  <ProgressBar value={progress} label="Downloading" />

  <RadioGroup
    bind:value={mode}
    label="Install mode"
    items={[
      { value: "copy", label: "Copy", description: "Copies the files." },
      { value: "link", label: "Link", disabled: true, disabledReason: "Needs developer mode" },
      { value: "move", label: "Move" },
    ]}
  />
  <output data-testid="mode">{mode}</output>

  <button type="button" onclick={() => (confirmOpen = true)}>Open confirm</button>
  <ConfirmDialog
    bind:open={confirmOpen}
    title="Uninstall mod"
    body="This removes the mod from the library."
    confirmLabel="Uninstall"
    {danger}
    {onconfirm}
  />
  <output data-testid="confirm-open">{confirmOpen}</output>
</BitsTooltip.Provider>
