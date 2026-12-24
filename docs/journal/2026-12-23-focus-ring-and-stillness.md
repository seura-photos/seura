# A focus ring you can see, and UI that stays put

2026-12-23

Both came from Nevada checking Seura's dialogs with the keyboard.

- **The focus ring.** With Clean up open, he thought nothing had the focus: Cancel did, but its ring was the same blue as the button. Claude Code suggested accentText with a wider gap, and noted that in light mode that's the same blue. The design session chose the text color with a 2 px gap instead. Measuring it turned up a second problem: in dark mode the old ring was only 2.4:1 against dialogs, below the 3:1 WCAG asks for, on every control and not only blue buttons. The accent now only means selected or on.
- **Nothing moves.** Nevada's rule: UI shouldn't move when something is selected. Claude Code applied it to Clean up and the custom export size, and asked whether it belonged in the interaction principles. It's now INT-7, with one allowance: detail that a choice turns on opens below what was clicked.
- **White wasn't enough over photos.** The design session had specified a plain white ring on the dark pills over photos. Building it, Claude Code found that the ring falls outside the pill, on the light surround, where white can't be seen. It gave every control over a photo the red-eye circle's white ring with a dark edge, and the design session agreed.
- **Tested on Windows and the Mac.** Nevada noticed two more things. A selected photo's blue outline replaced the ring, so nothing showed that the grid had the focus; Claude Code drew the ring directly around the outline, and the design session agreed. And nothing shows the focus when the Editor or Crop opens; the design session chose to leave that, since the whole view has the focus and its keys work at once. Dialogs now always show the ring, however they were opened.
