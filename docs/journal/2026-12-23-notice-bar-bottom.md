# The Library's notice bar moves to the bottom

2026-12-23

Selecting a photo with a problem, such as an edit file Seura can't read, showed a bar above the grid and pushed every photo down, out from under the pointer. With "nothing moves when you choose" now a rule (INT-7), the design session left the choice to Nevada, who decided on the bottom of the photo area.

- At the bottom there was one more way for photos to move: scrolled to the end, the grid grew as the bar went away, and the photos dropped. Claude Code first gave the grid room after its last row, which didn't help while the bar took its height from the grid; measuring in the app showed that. The bar now lies over the grid's bottom edge, as messages do, and the room lets the last photos be scrolled clear of it.
- Short messages ("Moved 3 photos to the Recycle Bin.") already show near the bottom, so they now sit just above the bar.
- The Viewer, the Editor and Review keep the bar at the top. There it comes with the photo, not with a choice among photos.
- The design session, reading #317, noticed a danger: select a photo in the bottom row and the bar appears under the pointer, so the second click of a double-click could land on Start over, which acts without asking. For its first half second, clicks now go through the bar to the photo beneath.
- It also noticed that the Viewer's arrows moved down when the bar appeared there. They're now centered on the whole photo area.
