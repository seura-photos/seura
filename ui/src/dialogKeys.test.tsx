import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ConfirmDelete } from "./ConfirmDelete";
import { ConfirmEnhance } from "./ConfirmEnhance";
import { ConfirmOpen } from "./ConfirmOpen";
import { ConfirmRemove } from "./RemoveFolder";
import type { Deleting, FolderInfo } from "./bindings";
import { dialogKeys, keepDialogKeys } from "./dialogKeys";
import { useStore } from "./store";

vi.mock("./bindings", () => ({ commands: {} }));

const summary: Deleting = {
  count: 2,
  editFiles: 0,
  synced: 0,
  service: null,
  readOnly: 0,
  cloudOnly: 0,
  cloudSize: 0,
  cloudService: null,
  noTrash: 0,
  fileProvider: [],
  fileProviderService: null,
};

const folder = { id: 1, name: "Holidays" } as FolderInfo;

const dialogs: [string, () => ReactElement, () => void][] = [
  [
    "Delete",
    () => <ConfirmDelete />,
    () => useStore.setState({ confirmingDelete: { ids: [1, 2], summary, download: false } }),
  ],
  [
    "Open",
    () => <ConfirmOpen />,
    () => useStore.setState({ confirmingOpen: { ids: [1, 2], count: 20, cloudOnly: 0 } }),
  ],
  [
    "Enhance",
    () => <ConfirmEnhance />,
    () =>
      useStore.setState({
        confirmingEnhance: {
          ids: [1, 2],
          cloudOnly: 1,
          cloudSize: 1000,
          onComputer: 1,
          byKey: false,
        },
      }),
  ],
  [
    "Remove folder",
    () => <ConfirmRemove folder={folder} onConfirm={vi.fn()} onCancel={vi.fn()} />,
    () => {},
  ],
];

describe("A dialog's keys stay in it (ACC-1, #120)", () => {
  afterEach(() => {
    cleanup();
    useStore.setState(useStore.getInitialState(), true);
  });

  for (const [name, dialog, open] of dialogs) {
    it(`${name}: keys don't reach the views behind, and Tab goes round its buttons`, () => {
      open();
      const behind = vi.fn();
      window.addEventListener("keydown", behind);
      render(dialog());
      const buttons = screen.getAllByRole("button");
      const cancel = document.activeElement as HTMLElement;
      expect(buttons).toContain(cancel);

      for (const key of ["3", "t", "Delete"]) fireEvent.keyDown(cancel, { key });
      fireEvent.keyDown(cancel, { key: "z", ctrlKey: true });
      expect(behind).not.toHaveBeenCalled();

      // Cancel is last, so Tab goes round to the first button, and back.
      fireEvent.keyDown(cancel, { key: "Tab" });
      expect(document.activeElement).toBe(buttons[0]);
      fireEvent.keyDown(buttons[0] as HTMLElement, { key: "Tab", shiftKey: true });
      expect(document.activeElement).toBe(cancel);
      window.removeEventListener("keydown", behind);
    });
  }
});

describe("Without the focus, an open dialog still keeps its keys (ACC-1)", () => {
  afterEach(cleanup);
  keepDialogKeys();

  function open(close = vi.fn()) {
    render(
      <div className="dialog-backdrop" data-testid="beside">
        <div className="dialog" role="dialog" onKeyDown={(event) => dialogKeys(event, close)}>
          <p>Blank</p>
          <p style={{ userSelect: "text" }}>A path</p>
          <button type="button">First</button>
          <button type="button">Last</button>
        </div>
      </div>,
    );
    return close;
  }

  it("a click beside it or on its blank parts leaves the focus where it is", () => {
    open();
    // False when the default, taking the focus away, was prevented.
    expect(fireEvent.mouseDown(screen.getByTestId("beside"))).toBe(false);
    expect(fireEvent.mouseDown(screen.getByText("Blank"))).toBe(false);
    expect(fireEvent.mouseDown(screen.getByText("A path"))).toBe(true);
    expect(fireEvent.mouseDown(screen.getByText("Last"))).toBe(true);
  });

  it("a key goes to the dialog, not to the views behind", () => {
    const behind = vi.fn();
    window.addEventListener("keydown", behind);
    const close = open();
    expect(document.activeElement).toBe(document.body);
    fireEvent.keyDown(document.body, { key: "3" });
    fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
    expect(behind).not.toHaveBeenCalled();
    fireEvent.keyDown(document.body, { key: "Tab" });
    expect(document.activeElement).toBe(screen.getByText("First"));
    (document.activeElement as HTMLElement).blur();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(close).toHaveBeenCalledOnce();

    // In a view the dialog is in, as the Editor's are.
    fireEvent.keyDown(screen.getByTestId("beside").parentElement as HTMLElement, { key: "3" });
    expect(behind).not.toHaveBeenCalled();

    cleanup();
    fireEvent.keyDown(document.body, { key: "3" });
    expect(behind).toHaveBeenCalledOnce();
    window.removeEventListener("keydown", behind);
  });
});
