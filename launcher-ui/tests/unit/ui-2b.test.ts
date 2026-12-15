import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { ProgressBar } from "../../src/components/ui";
import Kit2bHarness from "./harness/Kit2bHarness.svelte";

function radio(name: string): HTMLElement {
  return screen.getByRole("radio", { name });
}

async function openConfirm() {
  const trigger = screen.getByRole("button", { name: "Open confirm" });
  await userEvent.click(trigger);
  const dialog = await screen.findByRole("dialog", { name: "Uninstall mod" });
  return { trigger, dialog };
}

describe("ProgressBar", () => {
  it("progressbar_exposes_value", () => {
    render(ProgressBar, { value: 0.426, label: "Downloading" });
    const bar = screen.getByRole("progressbar", { name: "Downloading" });
    expect(bar.getAttribute("aria-valuenow")).toBe("43");
    expect(bar.getAttribute("aria-valuemin")).toBe("0");
    expect(bar.getAttribute("aria-valuemax")).toBe("100");
  });

  it("clamps out-of-range values", () => {
    render(ProgressBar, { value: 3, label: "Over" });
    expect(screen.getByRole("progressbar", { name: "Over" }).getAttribute("aria-valuenow")).toBe("100");
  });
});

describe("RadioGroup", () => {
  it("radiogroup_arrow_keys_move_and_skip_disabled", async () => {
    render(Kit2bHarness);
    expect(screen.getByRole("radiogroup", { name: "Install mode" })).toBeTruthy();
    expect((radio("Copy") as HTMLInputElement).checked).toBe(true);
    radio("Copy").focus();
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(radio("Move"));
    await waitFor(() => expect(screen.getByTestId("mode").textContent).toBe("move"));
    expect((radio("Move") as HTMLInputElement).checked).toBe(true);
    await userEvent.keyboard("{ArrowUp}");
    expect(document.activeElement).toBe(radio("Copy"));
    await waitFor(() => expect(screen.getByTestId("mode").textContent).toBe("copy"));
  });

  it("radiogroup_shows_disabled_reason", async () => {
    render(Kit2bHarness);
    const link = radio("Link");
    expect(link.hasAttribute("disabled") || link.getAttribute("aria-disabled") === "true").toBe(true);
    const reason = screen.getByText("Needs developer mode");
    expect(link.closest("label")?.contains(reason)).toBe(true);
    expect(link.getAttribute("aria-describedby")).toBe(reason.id);
    await userEvent.click(link);
    expect(screen.getByTestId("mode").textContent).toBe("copy");
    expect(radio("Copy").getAttribute("aria-describedby")).toBe(screen.getByText("Copies the files.").id);
  });
});

describe("ConfirmDialog", () => {
  it("confirm_dialog_escape_cancels_and_focuses_cancel", async () => {
    const onconfirm = vi.fn();
    render(Kit2bHarness, { onconfirm });
    const { trigger, dialog } = await openConfirm();
    const cancel = screen.getByRole("button", { name: "Cancel" });
    await waitFor(() => expect(document.activeElement).toBe(cancel));
    expect(cancel.className).toContain("variant-primary");
    expect(screen.getByRole("button", { name: "Uninstall" }).className).toContain("variant-danger");
    expect(dialog.textContent).toContain("This removes the mod from the library.");

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(onconfirm).not.toHaveBeenCalled();
    expect(screen.getByTestId("confirm-open").textContent).toBe("false");
    expect(document.activeElement).toBe(trigger);
  });

  it("confirm_dialog_stays_open_on_reject", async () => {
    let reject!: (e: Error) => void;
    const onconfirm = vi.fn(() => new Promise((_, rej) => (reject = rej)));
    render(Kit2bHarness, { onconfirm });
    await openConfirm();
    const confirm = screen.getByRole("button", { name: "Uninstall" });
    await userEvent.click(confirm);
    expect(onconfirm).toHaveBeenCalledOnce();
    await waitFor(() => expect(confirm.getAttribute("aria-busy")).toBe("true"));
    expect((confirm as HTMLButtonElement).disabled).toBe(true);

    const failure = new Error("Uninstall failed");
    failure.name = "QmCommandError";
    reject(failure);
    await waitFor(() => expect(confirm.getAttribute("aria-busy")).toBe("false"));
    expect((confirm as HTMLButtonElement).disabled).toBe(false);
    expect(screen.getByRole("dialog", { name: "Uninstall mod" })).toBeTruthy();
    expect(screen.getByTestId("confirm-open").textContent).toBe("true");
  });

  it("confirm_dialog_stays_open_while_pending", async () => {
    let resolve!: () => void;
    const onconfirm = vi.fn(() => new Promise<void>((res) => (resolve = res)));
    render(Kit2bHarness, { onconfirm });
    const { dialog } = await openConfirm();
    await userEvent.click(screen.getByRole("button", { name: "Uninstall" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Uninstall" }).getAttribute("aria-busy")).toBe("true"));

    await userEvent.keyboard("{Escape}");
    const close = screen.getByRole("button", { name: "Close" });
    expect((close as HTMLButtonElement).disabled).toBe(true);
    await userEvent.click(close);
    // A press on the backdrop reaches the dialog element itself, outside its box.
    fireEvent.pointerDown(dialog, { clientX: 500, clientY: 500 });
    expect(screen.getByRole("dialog", { name: "Uninstall mod" })).toBe(dialog);
    expect(screen.getByTestId("confirm-open").textContent).toBe("true");

    resolve();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("logs a rejection that call() did not route", async () => {
    const spy = vi.spyOn(console, "error").mockImplementation(() => {});
    const boom = new Error("boom");
    render(Kit2bHarness, { onconfirm: () => Promise.reject(boom) });
    await openConfirm();
    await userEvent.click(screen.getByRole("button", { name: "Uninstall" }));
    await waitFor(() => expect(spy).toHaveBeenCalledWith(boom));
    expect(screen.getByRole("dialog")).toBeTruthy();
    spy.mockRestore();
  });

  it("makes confirm primary and focused when danger is false", async () => {
    render(Kit2bHarness, { danger: false });
    await openConfirm();
    const confirm = screen.getByRole("button", { name: "Uninstall" });
    await waitFor(() => expect(document.activeElement).toBe(confirm));
    expect(confirm.className).toContain("variant-primary");
    expect(screen.getByRole("button", { name: "Cancel" }).className).toContain("variant-secondary");
  });
});
