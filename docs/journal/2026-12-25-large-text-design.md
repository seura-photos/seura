# What gives way at large text sizes

2026-12-25

Claude Code's audit measured every view at 1280 × 720 with larger text (#278). At 150%, Review's Next button is partly off the window; at 200%, the Library's grid gets 4% of it. That isn't rare: a 1920 × 1080 laptop at Windows' 150% scaling is a 1280 × 720 window.

The design session settled what gives way (wireframes, section 12). The cause of most of it was that everything grew with the text, side panels included, so at 200% the two panels took four fifths of the width. They now take a limited share. Toolbars stay on one line and drop words before buttons, since height is scarcer than width, and in a short window the Library's heading scrolls away with the photos.

Two of Claude Code's suggestions were taken as they were: a token for the edges of fields, and a darker pill behind the stars on a thumbnail.

**Added 2026-12-26.** Working out the limit for a short window, the design session noticed that the smallest window (720 pixels tall) couldn't fit on the very laptop it was chosen for, once the title bar and taskbar are counted. Claude Code measured it at that size, simulated rather than on a real screen: the window opened 160 pixels past the right edge, and at its smallest the status bar was behind the taskbar. The smallest window is now 1280 × 640, and Seura never opens larger than the free space (#336).
