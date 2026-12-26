# Large text in a small window, built

2026-12-25, slice 9 of M7 (#278). Claude Code built the design session's rules (wireframes, section 12; #322, #333) and measured them at 1280 × 720, in English and pseudo-translated, with Filter open too.

**The room for photos, as a share of the window:**

| View | 100% | 125% | 150% | 200% |
| --- | --- | --- | --- | --- |
| Library, heading scrolled away at 150% and more (first limit, 32rem) | 49% | 36% | 41% | 38% |
| Library, Filter open with one filter set | 38% | **21%** | scrolls away | scrolls away |
| Viewer | 69% | 63% | 60% | 56% |
| Editor | 62% | 56% | 50% | 47% |
| Review | 79% | 76% | 73% | 64% |

At 200% the Library had 4% before. Review's Next is whole at every size, and its row stays on one line.

**The widths changed once measured,** as the design allowed. Words leave the toolbars below 50rem, not 60: at 150% (53rem) they still fit, pseudo-translated too. In Review's row they leave below 62rem, not 70, so 125% keeps them. The app's name goes below 60rem.

**For the design session:** at 125% the window counts as tall (36rem), so the filters stay in place and leave the photos 21% of it, or 19% pseudo-translated.

**Found on the way,** all from things that grow beside a thumbnail that doesn't: the quick fixes were wider than the photo, and the "edited" badge was under the stars. The buttons now stop at 44 px, and with large text the badge sits above the stars.

**Answered, 2026-12-26:** the design session chose 38rem for a short window, not Claude Code's suggested 40, so the heading and filters now scroll away at 125% too.

**A 1920 × 1080 screen at 150% scaling** (the design session's question, 2026-12-26). It has 1280 × 720 to give, less the taskbar and the title bar. No such screen was at hand, so Claude Code ran builds with the window's sizes scaled up on ordinary screens, and measured the views at the heights that leaves.

- **Maximized, it fits:** about 1280 × 649 for the app. Photos get 47% of it in the Library, 36% with Filter open.
- **As a normal window, it doesn't.** It opens at 1440 × 900, so about 160 px of the right side is off the screen and the bottom is behind the taskbar. Made as small as it goes, 1280 × 720, about 80 px at the bottom are still out of reach.
- The views themselves fit at 1280 × 640, at every text size up to 200%, in English or pseudo-translated.

**The window now fits its screen** (#336). The design session made 1280 × 720 the smallest screen and 1280 × 640 the smallest window, and added that a window never opens larger than the free space, or partly off the screen. Claude Code built it before the window is created, so nothing jumps. Two details it settled:

- **Tauri's `preventOverflow` wasn't enough.** It holds to the smallest size even on a screen smaller than that, and leaves out the title bar on macOS. Seura works the size out itself, and asks Windows for the title bar's height each time, since it grows with the text size.
- **There was no position to correct.** Seura doesn't remember where its window was: it always opens in the middle of the main screen. That covers a second screen that's gone and a scaling that changed.

Checked on Windows with a build that asks for 5000 × 3000 and a minimum of 4000 × 2000: on a 3440 × 1440 screen it opened at exactly the space above the taskbar. The normal build opens at 1440 × 900 as before. The Mac's Settings window follows the same rule.

**On the Mac, the page came out 32 points short.** The Mac session measured it (macOS 26.6.2, 1728 × 1117): the window was 1440 × 900 with its title bar, not without it, and the oversized build stopped 32 points above the bottom of the screen. Tauri's "inner" size has the title bar in it on macOS, so the old minimum, 1280 × 720, had really been 688 there. Seura now adds the title bar to what it asks for. With the Dock showing, the window stayed clear of it; the odd 1 point in its height was a position on half a point, now rounded down.

**Measured again on the Mac, with the Dock showing:** the page is 1440 × 900, the oversized build fills exactly the space between the menu bar and the Dock, and the smallest window holds at 1280 × 640 inside its frame.
