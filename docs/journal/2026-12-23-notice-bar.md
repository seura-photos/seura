# The notice bar moves to the Info panel

2026-12-23

Selecting a photo with a problem, such as an edit file Seura can't read, showed a bar above the grid and pushed every photo down 70 px, out from under the pointer. That broke the new rule that nothing moves when you choose (INT-7). It took two tries to find it a better place.

- **First, over the bottom of the grid**, which the design session recommended and Nevada agreed to. Claude Code gave the grid room after its last row, and first let the bar take its height from the grid; measuring in the app showed the photos at the end still jumped, so the bar was laid over them instead.
- **The design session saw a trap in that**: click a photo in the bottom row and the bar appears under the pointer, so a double-click could press Start over, which acts at once. Claude Code tried it with real clicks in the running app, and it did. Letting clicks through for half a second fixed it.
- **Nevada asked: what if it were in the panel on the right, with the details and stars?** There it covers and moves nothing, so the room, the half second and a fix for the Viewer's arrows were all dropped. Claude Code and the design session both agreed.

It's pinned to the bottom of the Info panel in the Library and the Viewer, with the details scrolling above it. The Editor and Review have no panel, so they keep it above the photo. The design session shortened the text, since the panel already names the photo.

The one worry was that it would be easy to miss there. Nevada tried it and found it easy to spot: you look to the right for information about the photo you've just selected anyway, and it's about as far away as the bottom of the grid would be. What matters is that it isn't over the photo you've just clicked.
