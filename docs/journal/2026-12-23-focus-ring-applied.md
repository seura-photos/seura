# The new focus ring, applied

2026-12-23

The design session's ring (`2026-12-23-focus-ring-and-stillness.md`) is in the app: nearly black in light mode, nearly white in dark, with a 2 px gap. It also asked Claude Code to check that scrolling areas don't cut the ring off.

- **How it was checked.** A script gave every control on every main screen the focus, one at a time, in the running app on Windows, and compared the ring's edges with everything that scrolls or clips around it. Before running it, Claude Code had already made room in the two places the styles showed would cut it: Settings' scrolling page, and the zoom buttons, whose rounded box hid anything outside it.
- **What the script found.** One Editor slider lost the bottom of its ring, because moving the focus scrolled the panel only far enough to show the slider itself. Controls now ask for 4 px more when they're scrolled into view.
- **What only the pictures showed.** White alone disappears around the crop box and the Viewer's arrows: the ring sits just outside them, and in light mode that's the light surround, not a photo. The design had given red-eye circles a white ring with a thin dark edge; Claude Code gave the same ring to every control drawn directly over a photo or its surround. The visual design says plain white on the dark pills, so this goes back to the design session.
- Not checked on a Mac yet.
