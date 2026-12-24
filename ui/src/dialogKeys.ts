import type { KeyboardEvent } from "react";

/**
 * A dialog's keys (ACC-1): Esc closes it, and Tab and Shift+Tab go round
 * its buttons and fields, so the focus stays in it, stopping once at a group
 * of radio buttons, on the chosen one, whose arrow keys move within it. No key reaches the views behind,
 * which listen on the window: there a number would rate the selected
 * photos, Ctrl+Z undo, and Esc close the Viewer (#120).
 */
export function dialogKeys(event: KeyboardEvent<HTMLElement>, close: () => void) {
  event.stopPropagation();
  if (event.key === "Escape") {
    event.preventDefault();
    close();
  } else if (event.key === "Tab") {
    event.preventDefault();
    const all = [
      ...event.currentTarget.querySelectorAll<HTMLButtonElement | HTMLInputElement>(
        "button, input",
      ),
    ].filter(
      (control) =>
        !control.disabled &&
        control.tabIndex >= 0 &&
        !(control instanceof HTMLInputElement && control.type === "radio" && !control.checked),
    );
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    const next = event.shiftKey ? (at <= 0 ? all.length - 1 : at - 1) : (at + 1) % all.length;
    all[next]?.focus();
  }
}

/** What a click gives the focus to; anything else would take it away. */
const TAKES_FOCUS = "button, input, select, textarea, label, a, [tabindex]";

/** The dialog in front, if one is open: the last one, as one can open another. */
function openDialog(page: Document) {
  return [...page.querySelectorAll<HTMLElement>(".dialog-backdrop > *")].at(-1);
}

/**
 * Keeps an open dialog's keys when the focus leaves it. A click beside the
 * dialog, or on its blank parts, took the focus away, and the next key then
 * reached the views behind: a number rated the selected photos. So such a
 * click leaves the focus where it is, as in the system's own dialogs, and a
 * key pressed while nothing in it has the focus goes to the dialog.
 */
export function keepDialogKeys(page: Document = document) {
  page.addEventListener("mousedown", (event) => {
    const target = event.target;
    if (!(target instanceof Element)) return;
    const backdrop = target.closest(".dialog-backdrop");
    if (!backdrop) return;
    // Not the Editor around a dialog of its own, which would take it too.
    const takes = target.closest(TAKES_FOCUS);
    if (takes && backdrop.contains(takes)) return;
    // Text worth copying can still be selected.
    if (getComputedStyle(target).userSelect === "text") return;
    event.preventDefault();
  });
  page.addEventListener(
    "keydown",
    (event) => {
      const dialog = openDialog(page);
      // On the page itself, or a view the dialog is in.
      if (!dialog || event.target === dialog) return;
      if (!(event.target instanceof Node && event.target.contains(dialog))) return;
      event.stopImmediatePropagation();
      // What the dialog doesn't use stays the web view's, like copying text.
      if (!dialog.dispatchEvent(new KeyboardEvent("keydown", event))) event.preventDefault();
    },
    true,
  );
}
