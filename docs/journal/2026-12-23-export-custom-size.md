# 2026-12-23: Export's custom size field

- **Nevada noticed the Export dialog growing** while trying Tab on Windows (0.5.1): when the custom size field got the focus, "Enter a whole number of pixels, 16 or more." appeared in red, and everything shifted.
- **The cause was more than looks.** The field chose Custom whenever it got the focus. So using Tab to get past it changed the size from, say, Original to an empty custom one, and turned Export off, with no choice made. Settings has the same controls, and the same problem.
- **Fixed by Claude Code:**
  - Tab only passes through the field. Clicking in it, or typing, chooses Custom.
  - The message takes the place of the note about smaller photos, in a space that always fits both, so nothing moves. Nevada had asked for the note to always show for the same reason on 2026-11-04.
  - It's red only once something unusable has been typed. While the field is empty, it's an instruction, in the note's color.
- **Checked in the real app on Windows:** the dialog kept exactly the same height and place when the field was focused, clicked, and given a wrong and then a right size.
