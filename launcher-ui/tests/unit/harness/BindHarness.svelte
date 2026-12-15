<script lang="ts">
  import { Checkbox, Select, Switch, TextField } from "../../../src/components/ui";

  interface Props {
    onTextInput?: (e: Event) => void;
    textId?: string;
  }

  let { onTextInput, textId }: Props = $props();

  let checked = $state(false);
  let on = $state(false);
  let text = $state("");
  let pick = $state<number | undefined>(undefined);
</script>

<Checkbox bind:checked label="Accept" />
<Switch bind:checked={on} label="Enabled" />
<TextField bind:value={text} label="Name" oninput={onTextInput} id={textId} />
<Select
  bind:value={pick}
  label="Size"
  items={[
    { value: 1, label: "Small" },
    { value: 2, label: "Large" },
  ]}
/>

<output data-testid="state">{JSON.stringify({ checked, on, text, pick })}</output>
