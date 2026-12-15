<script lang="ts">
  import { Button, FieldRow, Inset, KeyValueList, Screen, ScrollRegion, Section, Splitter } from "../../../src/components/ui";

  interface Props {
    split?: number;
    onreset?: () => void;
  }

  let { split = $bindable(400), onreset }: Props = $props();
</script>

<Screen title="Layout">
  {#snippet actions()}
    <Button>Act</Button>
  {/snippet}
  <Section title="First" description="The first group.">
    <p>One</p>
  </Section>
  <Section title="Second">
    {#snippet actions()}
      <Button size="sm">Edit</Button>
    {/snippet}
    <KeyValueList
      label="Facts"
      items={[
        { label: "Version", value: "1.0.0" },
        { label: "Data folder", value: "C:\\QuarterMaster", mono: true, copy: true },
      ]}
    />
    <FieldRow label="Theme" help="How the launcher looks.">
      <select aria-label="Theme"><option>System</option></select>
    </FieldRow>
    <Inset><p>Nested</p></Inset>
  </Section>
</Screen>

<ScrollRegion label="Log lines"><p>Lines</p></ScrollRegion>
<Splitter bind:value={split} min={300} max={700} label="Resize the columns" {onreset} />
<output data-testid="split">{split}</output>
