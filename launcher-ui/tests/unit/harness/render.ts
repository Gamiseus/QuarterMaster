import type { Component } from "svelte";
import { render } from "@testing-library/svelte";
import ProviderHarness from "./ProviderHarness.svelte";

/** Render a kit component under the app-level Tooltip.Provider (needed by IconButton and Tooltip). */
export function renderWithTooltips(component: Component<any>, props: Record<string, unknown> = {}) {
  return render(ProviderHarness, { props: { component, props } });
}
