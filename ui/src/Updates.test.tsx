import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { UpdateStatus } from "./bindings";
import { UpdateNotice, UpdateSettings } from "./Updates";
import { checkText } from "./updateText";

const mocks = vi.hoisted(() => {
  const done = () => vi.fn(() => Promise.resolve({ status: "ok", data: null }));
  return {
    asked: null as unknown,
    changed: null as ((event: { payload: { status: unknown } }) => void) | null,
    commands: {
      updateStatus: () => Promise.resolve(mocks.asked),
      checkForUpdates: done(),
      installUpdate: done(),
      cancelUpdate: done(),
      putOffUpdate: done(),
      restartToUpdate: done(),
      openReleaseNotes: done(),
      openLink: done(),
    },
  };
});
vi.mock("./bindings", () => ({
  commands: mocks.commands,
  events: {
    updateChanged: {
      listen: (listener: typeof mocks.changed) => {
        mocks.changed = listener;
        return Promise.resolve(() => {});
      },
    },
  },
}));

const found: UpdateStatus = {
  lastChecked: "2026-12-24T17:41:00Z",
  checking: false,
  checkProblem: null,
  upToDate: false,
  version: "0.6.1",
  step: { kind: "available" },
  hidden: false,
  busy: null,
};
const none = { ...found, version: null };

async function show(element: React.ReactElement, status: UpdateStatus) {
  mocks.asked = status;
  render(element);
  await act(async () => {});
}
const change = (status: UpdateStatus) => act(() => mocks.changed?.({ payload: { status } }));
const button = (name: string) => screen.getByRole("button", { name });
const names = () => screen.queryAllByRole("button").map((each) => each.textContent);

describe("The update notice (SET-4, INT-6)", () => {
  let now = 0;
  beforeEach(() => {
    now = 10_000;
    vi.spyOn(performance, "now").mockImplementation(() => now);
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    for (const command of Object.values(mocks.commands))
      if ("mockClear" in command) command.mockClear();
  });

  it("shows nothing without an update, or one put off", async () => {
    await show(<UpdateNotice />, none);
    expect(screen.queryByRole("region")).toBeNull();
    change({ ...found, hidden: true });
    expect(screen.queryByRole("region")).toBeNull();
    expect(screen.getByRole("status").textContent).toBe("");
  });

  it("offers a version quietly, and never takes the focus", async () => {
    await show(<UpdateNotice />, found);
    expect(screen.getByRole("status").textContent).toBe("Seura Photos 0.6.1 is available.");
    expect(names()).toEqual(["Install", "Not now"]);
    expect(document.activeElement).toBe(document.body);
    fireEvent.click(screen.getByRole("link", { name: "What's new" }));
    expect(mocks.commands.openReleaseNotes).toHaveBeenCalled();
    fireEvent.click(button("Install"));
    expect(mocks.commands.installUpdate).toHaveBeenCalled();
    fireEvent.click(button("Not now"));
    expect(mocks.commands.putOffUpdate).toHaveBeenCalled();
  });

  it("waits for a batch to finish before appearing, then stays", async () => {
    await show(<UpdateNotice />, { ...found, busy: "export" });
    expect(screen.queryByRole("region")).toBeNull();
    change(found);
    expect(screen.getByRole("region")).toBeTruthy();
    change({ ...found, busy: "batch" });
    expect(screen.getByRole("region")).toBeTruthy();
  });

  it("shows the download, and announces only what matters", async () => {
    await show(<UpdateNotice />, found);
    change({ ...found, step: { kind: "downloading", percent: 43 } });
    expect(screen.getByText("Downloading Seura Photos 0.6.1… 43%")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toBe("Seura Photos 0.6.1 is available.");
    fireEvent.click(button("Cancel"));
    expect(mocks.commands.cancelUpdate).toHaveBeenCalled();
    change({ ...found, step: { kind: "ready", unsaved: false } });
    expect(screen.getByRole("status").textContent).toContain("is ready");
    expect(names()).toEqual(["Restart now", "Later"]);
  });

  it("doesn't take a click meant for Cancel as Restart now", async () => {
    await show(<UpdateNotice />, { ...found, step: { kind: "downloading", percent: 99 } });
    change({ ...found, step: { kind: "ready", unsaved: false } });
    now += 200;
    fireEvent.click(button("Restart now"));
    expect(mocks.commands.restartToUpdate).not.toHaveBeenCalled();
    now += 1000;
    fireEvent.click(button("Restart now"));
    expect(mocks.commands.restartToUpdate).toHaveBeenCalledTimes(1);
  });

  it("turns Restart now off while something is under way, saying why", async () => {
    await show(<UpdateNotice />, {
      ...found,
      step: { kind: "ready", unsaved: false },
      busy: "export",
    });
    now += 1000;
    const restart = button("Restart now");
    expect(restart.getAttribute("aria-disabled")).toBe("true");
    expect(restart.title).toBe("After the export finishes");
    fireEvent.click(restart);
    expect(mocks.commands.restartToUpdate).not.toHaveBeenCalled();
  });

  it("says when a change couldn't be saved, and why an update failed", async () => {
    await show(<UpdateNotice />, { ...found, step: { kind: "ready", unsaved: true } });
    expect(screen.getByRole("status").textContent).toContain("couldn't be saved");
    change({ ...found, step: { kind: "downloadFailed", problem: { kind: "offline" } } });
    expect(screen.getByRole("status").textContent).toBe(
      "Couldn't download Seura Photos 0.6.1: there's no internet connection.",
    );
    change({ ...found, step: { kind: "downloadFailed", problem: { kind: "unverified" } } });
    expect(screen.getByRole("status").textContent).toBe(
      "The download couldn't be verified, so it wasn't installed.",
    );
    const full = { kind: "other", reason: "The disk is full." } as const;
    change({ ...found, step: { kind: "installFailed", problem: full } });
    expect(screen.getByRole("status").textContent).toBe(
      "Couldn't install Seura Photos 0.6.1: The disk is full.",
    );
    expect(names()).toEqual(["Try again", "Get it from the website", "Not now"]);
    fireEvent.click(button("Get it from the website"));
    expect(mocks.commands.openLink).toHaveBeenCalledWith("website");
  });

  it("keeps the focus in the notice when its button goes, and only then (ACC-1)", async () => {
    await show(<UpdateNotice />, found);
    button("Install").focus();
    change({ ...found, step: { kind: "downloading", percent: null } });
    expect(document.activeElement).toBe(button("Cancel"));
    await act(async () => button("Cancel").blur());
    change({ ...found, step: { kind: "ready", unsaved: false } });
    expect(document.activeElement).toBe(document.body);
  });
});

describe("Updates in Settings (SET-2, SET-4)", () => {
  afterEach(cleanup);

  it("checks when asked, and offers what's found without Not now", async () => {
    await show(<UpdateSettings />, none);
    fireEvent.click(button("Check now"));
    expect(mocks.commands.checkForUpdates).toHaveBeenCalled();
    change({ ...none, checking: true });
    expect(button("Check now").hasAttribute("disabled")).toBe(true);
    // One put off in the Library is still offered here.
    change({ ...found, hidden: true });
    expect(names()).toEqual(["Check now", "Install"]);
    change({ ...found, hidden: true, step: { kind: "ready", unsaved: false } });
    expect(names()).toEqual(["Check now", "Restart now"]);
  });

  it("says what the last check found", () => {
    const at = new Date(2026, 11, 24, 9, 41);
    const checked = { ...none, lastChecked: at.toISOString() };
    const text = (status: UpdateStatus, day = 24) =>
      checkText(status, new Date(2026, 11, day, 23, 0)).replace(/\s/g, " ");
    expect(text({ ...none, lastChecked: null })).toBe("Not checked yet");
    expect(text(checked)).toMatch(/^Last checked today at 0?9:41/);
    expect(text(checked, 25)).toMatch(/^Last checked yesterday at 0?9:41/);
    expect(text(checked, 27)).toMatch(/^Last checked .*2026/);
    expect(text({ ...checked, upToDate: true })).toMatch(
      /^You have the latest version\. Last checked today at/,
    );
    expect(text({ ...checked, checking: true })).toBe("Checking…");
    expect(text({ ...checked, checkProblem: { kind: "offline" } })).toBe(
      "Couldn't check: there's no internet connection",
    );
    expect(text(found)).toBe("Seura Photos 0.6.1 is available");
  });
});
