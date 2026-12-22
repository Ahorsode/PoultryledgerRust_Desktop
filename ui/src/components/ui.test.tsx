// @vitest-environment jsdom
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ConfirmDialog, DeleteConfirmationDialog, Dialog } from "./ui";

afterEach(cleanup);

function AddHouse() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button onClick={() => setOpen(true)}>open</button>
      {/* Inline handler on purpose: its identity changes on every render. */}
      <Dialog isOpen={open} onOpenChange={(o) => setOpen(o)} title="Add a house">
        <input aria-label="House name" />
        <input aria-label="Capacity" />
      </Dialog>
    </>
  );
}

describe("Dialog", () => {
  it("focuses the first field, not the Close button, and types in order", async () => {
    const user = userEvent.setup();
    render(<AddHouse />);
    await user.click(screen.getByText("open"));
    expect(document.activeElement).toBe(screen.getByLabelText("House name"));
    await user.keyboard("House 1{Tab}2000");
    expect(screen.getByLabelText<HTMLInputElement>("House name").value).toBe("House 1");
    expect(screen.getByLabelText<HTMLInputElement>("Capacity").value).toBe("2000");
  });

  it("keeps Tab inside, and goes back to where the person was", async () => {
    const user = userEvent.setup();
    render(<AddHouse />);
    await user.click(screen.getByText("open"));
    await user.tab({ shift: true });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Close" }));
    await user.tab({ shift: true });
    expect(document.activeElement).toBe(screen.getByLabelText("Capacity"));
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Close" }));
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(screen.getByText("open"));
  });

  it("closes only the top dialog on Escape", async () => {
    const user = userEvent.setup();
    const closeBottom = vi.fn();
    const closeTop = vi.fn();
    render(
      <>
        <Dialog isOpen onOpenChange={closeBottom} title="Add a flock">
          <input aria-label="Flock name" />
        </Dialog>
        <Dialog isOpen onOpenChange={closeTop} title="Add a house">
          <input aria-label="House name" />
        </Dialog>
      </>,
    );
    await user.keyboard("{Escape}");
    expect(closeTop).toHaveBeenCalledWith(false);
    expect(closeBottom).not.toHaveBeenCalled();
  });
});

describe("ConfirmDialog", () => {
  it("starts on Cancel, so Enter alone never deletes", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    const onConfirm = vi.fn();
    render(<ConfirmDialog isOpen onClose={onClose} onConfirm={onConfirm} title="Delete House 1?" message="Sure?" confirmLabel="Delete" />);
    await user.keyboard("{Enter}");
    expect(onClose).toHaveBeenCalled();
    expect(onConfirm).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Delete" }));
    expect(onConfirm).toHaveBeenCalledOnce();
  });
});

describe("DeleteConfirmationDialog", () => {
  it("keeps focus while typing and asks for a clear reason", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    render(<DeleteConfirmationDialog isOpen onClose={() => {}} onConfirm={onConfirm} itemName="Broilers" />);
    const reason = screen.getByLabelText<HTMLInputElement>(/Reason for deleting/);
    await user.keyboard("dup");
    expect(document.activeElement).toBe(reason);
    expect(reason.value).toBe("dup");
    await user.click(screen.getByRole("button", { name: "Delete" }));
    expect(screen.getByRole("alert").textContent).toBe("Add a few more words so the reason is clear.");
    await user.clear(reason);
    await user.type(reason, " entered twice ");
    await user.click(screen.getByRole("button", { name: "Delete" }));
    expect(onConfirm).toHaveBeenCalledWith("entered twice");
  });
});
