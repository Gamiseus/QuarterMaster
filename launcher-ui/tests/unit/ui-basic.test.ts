import { describe, expect, it, vi } from "vitest";
import { createRawSnippet } from "svelte";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { Button, Checkbox, IconButton, Select } from "../../src/components/ui";
import { IconLock } from "../../src/components/icons";
import { renderWithTooltips } from "./harness/render";
import BindHarness from "./harness/BindHarness.svelte";

function state() {
  return JSON.parse(screen.getByTestId("state").textContent ?? "{}");
}

describe("Button", () => {
  it("fires onclick and forwards class and attributes", async () => {
    const onclick = vi.fn();
    render(Button, { onclick, class: "extra", "data-testid": "b", children: textSnippet("Go") });
    const button = screen.getByTestId("b");
    expect(button.className).toContain("extra");
    expect(button.className).toContain("variant-secondary");
    await userEvent.click(button);
    expect(onclick).toHaveBeenCalledOnce();
  });

  it("does not fire onclick when disabled", async () => {
    const onclick = vi.fn();
    render(Button, { onclick, disabled: true, children: textSnippet("Go") });
    await userEvent.click(screen.getByRole("button"));
    expect(onclick).not.toHaveBeenCalled();
  });
});

describe("IconButton", () => {
  it("uses label as the accessible name and fires onclick", async () => {
    const onclick = vi.fn();
    renderWithTooltips(IconButton, { icon: IconLock, label: "Lock mod", onclick });
    const button = screen.getByRole("button", { name: "Lock mod" });
    expect(button.getAttribute("aria-label")).toBe("Lock mod");
    await userEvent.click(button);
    expect(onclick).toHaveBeenCalledOnce();
  });
});

describe("Checkbox", () => {
  it("toggles on Space and reports checked", async () => {
    render(BindHarness);
    const box = screen.getByRole("checkbox", { name: "Accept" });
    expect((box as HTMLInputElement).checked).toBe(false);
    box.focus();
    await userEvent.keyboard(" ");
    expect((box as HTMLInputElement).checked).toBe(true);
    expect(state().checked).toBe(true);
    await userEvent.keyboard(" ");
    expect(state().checked).toBe(false);
  });
});

describe("Checkbox label", () => {
  it("toggles when the label text is clicked", async () => {
    render(BindHarness);
    await userEvent.click(screen.getByText("Accept"));
    expect(state().checked).toBe(true);
  });

  it("keeps the accessible name when the label is visually hidden", () => {
    render(Checkbox, { label: "Select all", hideLabel: true });
    expect(screen.getByRole("checkbox", { name: "Select all" })).toBeTruthy();
  });
});

describe("Switch", () => {
  it("toggles on Enter and Space", async () => {
    render(BindHarness);
    const sw = screen.getByRole("switch", { name: "Enabled" });
    sw.focus();
    await userEvent.keyboard("{Enter}");
    expect(state().on).toBe(true);
    await userEvent.keyboard(" ");
    expect(state().on).toBe(false);
  });

  it("toggles when the label text is clicked", async () => {
    render(BindHarness);
    await userEvent.click(screen.getByText("Enabled"));
    expect(state().on).toBe(true);
  });
});

describe("TextField", () => {
  it("binds value and is labelled", async () => {
    render(BindHarness);
    const input = screen.getByLabelText("Name");
    await userEvent.type(input, "abc");
    expect(state().text).toBe("abc");
  });
});

describe("TextField handlers and id", () => {
  it("calls a consumer oninput and still updates the bound value", async () => {
    const onTextInput = vi.fn();
    render(BindHarness, { onTextInput });
    await userEvent.type(screen.getByLabelText("Name"), "hi");
    expect(onTextInput).toHaveBeenCalledTimes(2);
    expect(state().text).toBe("hi");
  });

  it("keeps the label connected when a consumer id is passed", () => {
    render(BindHarness, { textId: "my-name" });
    expect(screen.getByLabelText("Name").id).toBe("my-name");
  });
});

describe("Select extras", () => {
  const items = [
    { value: 1, label: "Small" },
    { value: 2, label: "Large" },
  ];

  it("selects with ArrowDown, ArrowDown, Enter and announces the value", async () => {
    render(BindHarness);
    const trigger = screen.getByRole("combobox", { name: /^Size/ });
    trigger.focus();
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    expect(state().pick).toBe(2);
    expect(screen.getByRole("combobox", { name: "Size Large" })).toBeTruthy();
  });

  it("forwards rest attributes to the trigger and class to the wrapper", () => {
    const { container } = render(Select, { items, label: "Size", class: "extra", "data-testid": "sel" });
    const trigger = screen.getByTestId("sel");
    expect(trigger.getAttribute("role")).toBe("combobox");
    expect(container.querySelector(".extra")).not.toBeNull();
  });

  it("keeps the selected value when items are reordered", async () => {
    const { rerender } = render(Select, { items, label: "Size", value: 2 });
    expect(screen.getByRole("combobox").textContent).toContain("Large");
    await rerender({ items: [...items].reverse(), label: "Size", value: 2 });
    expect(screen.getByRole("combobox").textContent).toContain("Large");
  });
});

// Minimal snippet for children props in plain render() calls.
function textSnippet(text: string) {
  return createRawSnippet(() => ({ render: () => `<span>${text}</span>` }));
}
