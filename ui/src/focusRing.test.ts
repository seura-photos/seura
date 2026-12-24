import { describe, expect, it } from "vitest";
import { showFocus } from "./focusRing";

const press = (page: Document, key: string) =>
  page.body.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));

describe("The focus ring on a Mac (ACC-1)", () => {
  it("shows from a key that moves the focus until the next click", () => {
    const page = document.implementation.createHTMLDocument();
    const root = page.documentElement;
    // As a dialog does with its keys.
    page.body.addEventListener("keydown", (event) => event.stopPropagation());
    showFocus("mac", root);
    expect("mac" in root.dataset).toBe(true);
    press(page, "3");
    expect("keys" in root.dataset).toBe(false);
    press(page, "Tab");
    expect("keys" in root.dataset).toBe(true);
    page.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect("keys" in root.dataset).toBe(false);
    press(page, "ArrowDown");
    expect("keys" in root.dataset).toBe(true);
  });

  it("leaves Windows to its web view", () => {
    const page = document.implementation.createHTMLDocument();
    showFocus("windows", page.documentElement);
    press(page, "Tab");
    expect(Object.keys(page.documentElement.dataset)).toEqual([]);
  });
});
