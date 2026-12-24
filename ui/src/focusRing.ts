/** Keys that move the focus, so where it is must show (ACC-1). */
const MOVES = new Set([
  "Tab",
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
  "Home",
  "End",
  "PageUp",
  "PageDown",
]);

/**
 * Shows the focus on a Mac. Seura moves it itself in dialogs, menus and the
 * grid, and after a click the Mac's web view doesn't count such a move as
 * `:focus-visible`, even when a key made it, so there was no ring to see.
 * `data-mac` shows it in dialogs always, as on Windows, and `data-keys`
 * everywhere, from a key that moves it to the next click. Windows' web view
 * needs neither.
 */
export function showFocus(system: string, root: HTMLElement = document.documentElement) {
  if (system !== "mac") return;
  root.dataset.mac = "";
  const page = root.ownerDocument;
  // Capturing, since dialogs keep their keys from the window.
  page.addEventListener(
    "keydown",
    (event) => {
      if (MOVES.has(event.key)) root.dataset.keys = "";
    },
    true,
  );
  page.addEventListener("pointerdown", () => delete root.dataset.keys, true);
}
