# The edit format's last questions before 1.0

2026-12-24

Claude Code compared the edit format's specification with what Seura and the checker do, and brought seven questions to the design session (#280), each with a recommendation. The design session agreed with six and changed part of one: history treats a switched-off operation as absent, rather than being removed whenever one is involved. What's recorded is then always what the photo looked like, and undo keeps working.

It also reviewed the whole formulas appendix, by writing a separate implementation from the text alone and comparing it with every test vector and reference image. All matched. Reading it with the freeze in mind still turned up things to fix:

- The right half of a photo with an odd width came out one pixel too wide, because the crop's left edge and its width are rounded separately. It's now cut off at the frame's edge. The design session had approved the old rule in October.
- Crop fractions saved to four decimals can land an edge on the wrong pixel in photos over 10,000 pixels across, such as those from 200-megapixel phones.
- An older app saving a newer file could have put a new operation out of order, and made the file invalid for the newer app.
- The checker and Seura disagreed about which dates are valid.

The changes are in edit-format's "Settle the open questions before 1.0".
