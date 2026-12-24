# The new focus ring, applied

2026-12-23

The design session's ring (`2026-12-23-focus-ring-and-stillness.md`) is in the app: nearly black in light mode, nearly white in dark, with a 2 px gap. It also asked Claude Code to check that scrolling areas don't cut the ring off.

- **How it was checked.** A script gave every control on every main screen the focus, one at a time, in the running app on Windows, and compared the ring's edges with everything that scrolls or clips around it. Before running it, Claude Code had already made room in the two places the styles showed would cut it: Settings' scrolling page, and the zoom buttons, whose rounded box hid anything outside it.
- **What the script found.** One Editor slider lost the bottom of its ring, because moving the focus scrolled the panel only far enough to show the slider itself. Controls now ask for 4 px more when they're scrolled into view.
- **What only the pictures showed.** White alone disappears around the crop box and the Viewer's arrows: the ring sits just outside them, and in light mode that's the light surround, not a photo. The design had given red-eye circles a white ring with a thin dark edge; Claude Code gave the same ring to every control drawn directly over a photo or its surround. The visual design says plain white on the dark pills, so this goes back to the design session.

**Nevada's test on both machines** found what the script had missed:

- **No ring when a dialog opened, on Windows.** Claude Code had said Cancel showed one straight away. It didn't: the script pressed a key first, and after a key the web view shows the ring by itself. After a click it doesn't. The Mac was already told to show it always in dialogs; now both are.
- **A folder's ring was covered by the next heading.** The script had only looked for areas that cut the ring off, not for something drawn over it. It now looks for both, and found the first folder's ring covered too.
- **A selected photo didn't show that it had the focus**, in the grid or the filmstrip: the blue outline took the ring's place. The ring now goes around the blue outline. The visual design doesn't cover this, so it goes to the design session.
- The script now opens dialogs with real mouse clicks as well. Run on the build Nevada tested, it fails on the dialogs and the folders.
