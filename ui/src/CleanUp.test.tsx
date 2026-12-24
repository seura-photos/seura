import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CleanupDone, CleanupSummary, FolderInfo } from "./bindings";
import { CleanUp } from "./CleanUp";
import { MoreButton } from "./MoreButton";
import { useStore } from "./store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok", data });

const mocks = vi.hoisted(() => ({
  cacheSize: vi.fn(),
  cleanupPreview: vi.fn(),
  cleanUp: vi.fn(),
  exportStart: vi.fn(),
}));

vi.mock("./bindings", () => ({ commands: mocks }));

const summer: FolderInfo = {
  id: 7,
  root: null,
  parent: 1,
  path: "C:\\Photos\\Summer",
  name: "Summer",
  photos: 5,
  total: 9,
  available: true,
};

const done = (change: Partial<CleanupDone> = {}): CleanupDone => ({
  removed: 3,
  readOnly: 0,
  noTrash: 0,
  fileProvider: 0,
  notConnected: 0,
  failed: 0,
  failedReason: null,
  cacheProblem: null,
  reset: false,
  resetProblem: null,
  ...change,
});

const summary = (change: Partial<CleanupSummary> = {}): CleanupSummary => ({
  editFiles: 3,
  orphans: 0,
  notConnected: 0,
  size: 2048,
  photosLosing: 2,
  edited: [11, 12],
  ...change,
});

const box = (name: RegExp) => screen.getByRole<HTMLInputElement>("checkbox", { name });
const radio = (name: RegExp) => screen.getByRole<HTMLInputElement>("radio", { name });
const button = (name: string) => screen.getByRole<HTMLButtonElement>("button", { name });

describe("Clean up (CLN-1 to CLN-4)", () => {
  const reload = vi.fn();

  beforeEach(() => {
    mocks.cacheSize.mockImplementation(() => ok(52_428_800));
    mocks.cleanupPreview.mockImplementation(() => ok(summary()));
    mocks.cleanUp.mockImplementation(() => ok(done()));
    mocks.exportStart.mockImplementation(() => ok({}));
    vi.stubGlobal("location", { ...window.location, reload });
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
    vi.unstubAllGlobals();
    useStore.setState(useStore.getInitialState(), true);
  });

  async function open(folder?: FolderInfo) {
    render(<CleanUp />);
    useStore.getState().askCleanUp(folder);
    await screen.findByRole("dialog", { name: "Clean up" });
  }

  it("opens from ⋯ with nothing chosen and Cancel focused; Esc closes it", async () => {
    render(
      <>
        <MoreButton />
        <CleanUp />
      </>,
    );
    fireEvent.click(button("More"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Clean up…" }));
    const dialog = await screen.findByRole("dialog", { name: "Clean up" });
    expect(document.activeElement).toBe(button("Cancel"));
    expect(radio(/whole library/).checked).toBe(true);
    for (const each of screen.getAllByRole<HTMLInputElement>("checkbox"))
      expect(each.checked).toBe(false);
    expect(button("Move to Recycle Bin").disabled).toBe(true);
    fireEvent.keyDown(dialog, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(mocks.cleanUp).not.toHaveBeenCalled();
  });

  it("is off in ⋯ while a photo is open", () => {
    useStore.setState({ viewing: 4 });
    render(<MoreButton />);
    fireEvent.click(button("More"));
    const item = screen.getByRole<HTMLButtonElement>("menuitem", { name: "Clean up…" });
    expect(item.disabled).toBe(true);
    useStore.getState().askCleanUp();
    expect(useStore.getState().cleaningUp).toBeNull();
  });

  it("starts from a folder's menu with that folder, and offers its edit files only", async () => {
    await open(summer);
    expect(radio(/This folder: Summer/).checked).toBe(true);
    expect(box(/^The cache/).disabled).toBe(true);
    expect(box(/^Reset Seura/).disabled).toBe(true);
    fireEvent.click(box(/^Edit files/));
    fireEvent.click(box(/Include subfolders/));
    await waitFor(() => expect(button("Move to Recycle Bin").disabled).toBe(false));
    fireEvent.click(button("Move to Recycle Bin"));
    await waitFor(() =>
      expect(mocks.cleanUp).toHaveBeenCalledWith(
        { kind: "folder", id: 7, root: null, subfolders: true },
        { editFiles: true, cache: false, everything: false },
      ),
    );
    await waitFor(() =>
      expect(useStore.getState().notice).toBe("Moved 3 edit files to the Recycle Bin."),
    );
    expect(reload).not.toHaveBeenCalled();
  });

  it("ticks edit files for orphans, and forgets choices from another scope", async () => {
    await open();
    fireEvent.click(box(/^The cache/));
    fireEvent.click(radio(/photos are gone/));
    expect(box(/^Edit files/).checked).toBe(true);
    expect(box(/^The cache/).checked).toBe(false);
    fireEvent.click(radio(/whole library/));
    expect(box(/^Edit files/).checked).toBe(false);
  });

  it("leads with the photos that lose their edits (CLN-3), and offers to export them", async () => {
    await open();
    fireEvent.click(box(/^Edit files/));
    const status = screen.getByRole("status");
    await waitFor(() =>
      expect(status.firstElementChild?.textContent).toBe(
        "2 photos will lose their edits, tags, or ratings.",
      ),
    );
    fireEvent.click(button("Export edited photos first…"));
    await waitFor(() => expect(mocks.exportStart).toHaveBeenCalledWith([11, 12]));
    expect(useStore.getState().cleaningUp).toBeNull();
    expect(mocks.cleanUp).not.toHaveBeenCalled();
  });

  it("can't be confirmed with no edit files, or before they're counted", async () => {
    let answer: (value: unknown) => void = () => {};
    mocks.cleanupPreview.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    await open();
    fireEvent.click(box(/^Edit files/));
    expect(button("Move to Recycle Bin").disabled).toBe(true);
    answer({ status: "ok", data: summary({ editFiles: 0, size: 0, photosLosing: 0, edited: [] }) });
    await screen.findByText("There are no edit files here to remove.");
    expect(button("Move to Recycle Bin").disabled).toBe(true);
  });

  it("says what orphaned edit files may hold, and what stays on a drive that's away", async () => {
    mocks.cleanupPreview.mockImplementation((place: { kind: string }) =>
      ok(
        place.kind === "orphans"
          ? summary({ editFiles: 2, orphans: 2, photosLosing: 0, edited: [] })
          : summary({ orphans: 1, notConnected: 12 }),
      ),
    );
    await open();
    fireEvent.click(box(/^Edit files/));
    const status = screen.getByRole("status");
    await waitFor(() =>
      expect(status.textContent).toContain("1 of these edit files is for a photo that's gone."),
    );
    expect(status.textContent).toContain(
      "12 edit files are on a drive that isn't connected, so they'll be left as they are.",
    );
    fireEvent.click(radio(/photos are gone/));
    await waitFor(() =>
      expect(status.textContent).toContain("If you moved or renamed these photos, their edits"),
    );
    expect(status.textContent).not.toContain("of these edit files");
  });

  it("only says what stays when every edit file is on a drive that's away", async () => {
    mocks.cleanupPreview.mockImplementation(() =>
      ok(summary({ editFiles: 0, notConnected: 1, size: 0, photosLosing: 0, edited: [] })),
    );
    await open();
    fireEvent.click(box(/^Edit files/));
    await within(screen.getByRole("status")).findByText(
      "1 edit file is on a drive that isn't connected, so it'll be left as it is.",
    );
    expect(screen.queryByText(/no edit files here/)).toBeNull();
    expect(button("Move to Recycle Bin").disabled).toBe(true);
  });

  it("names what the main button does", async () => {
    await open();
    button("Move to Recycle Bin");
    fireEvent.click(box(/^The cache/));
    button("Clear the cache");
    fireEvent.click(box(/^Edit files/));
    button("Clean up");
    fireEvent.click(box(/^Reset Seura/));
    button("Reset Seura…");
  });

  it("says the cache alone is cleared, not moved (decision 0018)", async () => {
    mocks.cleanUp.mockImplementation(() => ok(done({ removed: 0 })));
    await open();
    fireEvent.click(box(/^The cache/));
    fireEvent.click(button("Clear the cache"));
    await waitFor(() =>
      expect(useStore.getState().notice).toBe("Cleared. Thumbnails are being made again."),
    );
  });

  it("locks the cache with Reset Seura, asks once more, and starts again (CLN-2)", async () => {
    mocks.cleanUp.mockImplementation(() => ok(done({ removed: 0, reset: true })));
    await open();
    fireEvent.click(box(/^Reset Seura/));
    expect(box(/^The cache/).checked).toBe(true);
    expect(box(/^The cache/).disabled).toBe(true);
    expect(box(/^Edit files/).checked).toBe(false);
    fireEvent.click(button("Reset Seura…"));
    const asking = await screen.findByRole("alertdialog", { name: "Reset Seura Photos?" });
    expect(asking.textContent).toContain("Your edits, tags, and ratings stay beside your photos.");
    expect(document.activeElement).toBe(button("Cancel"));
    expect(mocks.cleanUp).not.toHaveBeenCalled();
    // Cancel goes back to the choices, as they were.
    fireEvent.click(button("Cancel"));
    expect(box(/^Reset Seura/).checked).toBe(true);
    // With the focus, so its keys still work and reach nothing behind it.
    expect(document.activeElement).toBe(button("Cancel"));
    fireEvent.click(button("Reset Seura…"));
    fireEvent.click(button("Reset"));
    await waitFor(() => expect(reload).toHaveBeenCalled());
    expect(mocks.cleanUp).toHaveBeenCalledWith(
      { kind: "library" },
      { editFiles: false, cache: true, everything: true },
    );
  });

  it("says when the edits go too, and what a reset left, before Welcome", async () => {
    mocks.cleanUp.mockImplementation(() => ok(done({ readOnly: 1, notConnected: 2, reset: true })));
    await open();
    fireEvent.click(box(/^Edit files/));
    fireEvent.click(box(/^Reset Seura/));
    await waitFor(() => expect(button("Reset Seura…").disabled).toBe(false));
    fireEvent.click(button("Reset Seura…"));
    const asking = await screen.findByRole("alertdialog", { name: "Reset Seura Photos?" });
    expect(asking.textContent).toContain("Your edits, tags, and ratings go to the Recycle Bin.");
    fireEvent.click(button("Reset"));
    const left = await screen.findByRole("alertdialog", { name: /some things were left/ });
    expect(left.textContent).toContain("1 edit file is in a read-only folder");
    expect(left.textContent).toContain("2 edit files are on a drive that isn't connected");
    expect(reload).not.toHaveBeenCalled();
    fireEvent.click(button("OK"));
    expect(reload).toHaveBeenCalled();
  });

  it("keeps the focus while it works, so no key reaches the Library behind", async () => {
    mocks.cleanUp.mockImplementation(() => new Promise(() => {}));
    await open();
    fireEvent.click(box(/^The cache/));
    fireEvent.click(button("Clear the cache"));
    await screen.findByText("Cleaning up…");
    expect(document.activeElement).toBe(screen.getByRole("dialog"));
  });

  it("stays in the Library when the reset couldn't be done", async () => {
    mocks.cleanUp.mockImplementation(() =>
      ok(done({ removed: 0, resetProblem: "no Recycle Bin there" })),
    );
    await open();
    fireEvent.click(box(/^Reset Seura/));
    fireEvent.click(button("Reset Seura…"));
    fireEvent.click(await screen.findByRole("button", { name: "Reset" }));
    await waitFor(() =>
      expect(useStore.getState().notice).toBe("Seura wasn't reset: no Recycle Bin there"),
    );
    expect(reload).not.toHaveBeenCalled();
  });

  it("waits for an export, which reads the edit files", () => {
    useStore.setState({ exportRunning: true });
    useStore.getState().askCleanUp();
    expect(useStore.getState().cleaningUp).toBeNull();
    expect(useStore.getState().notice).toBe("Clean up can start once the export has finished.");
  });
});
