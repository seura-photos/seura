# 2026-12-24: Edit format 1.0

M7 slice 11 (#280), and what's left of slice 8.

- **Decoding colors in full (#188) moves to after 1.0.** Claude Code suggested it and Nevada agreed. Slice 8 needed no new code: its other fixes were already in, and #258 waits for the performance audit.
- **Before freezing the format, Claude Code compared the specification with what Seura and `check.py` do,** since after 1.0 its meaning can't change.
- **All 465 edit files on Nevada's Windows computer pass `check.py`,** read only. They were written by eight versions of Seura, from 0.1.1 to 0.5.1.
- **Two mistakes in Seura, both fixed.** A whole number written `3.0` is valid, but Seura read such a rating as unrated and couldn't clear it. And Undo applied a change that had a field it didn't know, where the format says to refuse a change it doesn't understand. Seura never writes either, so only another app's files, or a later version's, could have shown them.
- **One mistake in `check.py`:** it rejected a file from a newer minor version with a core operation 1.0 doesn't know, unless that came last. Seura reads such files correctly. The test file for newer versions happened to have none.
- **Questions of meaning go to the design session,** the main one being operations another app has switched off: Seura changes their settings without switching them on, so the slider seems to do nothing, and undoing their removal brings them back switched on.
- **The `v1.0.0` tag waits.** Claude Code suggested tagging after the beta rather than before, since a gap found by testers couldn't be fixed once the format is frozen. Nevada agreed, and suggested waiting further, for the official 1.0 release.
- **The design session answered in edit-format #19,** which Seura now follows. It accepted Claude Code's seven recommendations with one change: rather than dropping the history when a switched-off operation is involved, the history treats one as absent, so Undo keeps working and always brings back how the photo looked.
- **Its review of the formulas appendix found a rounding mistake** that Claude Code's comparison had missed: the left edge and the width of a crop round separately, so the right half of a photo with an odd width came out a pixel too wide, repeating the last column. It also found that four decimals can put a crop's edge on the wrong pixel in photos over 10,000 pixels across. Crops are now cut off at the photo's edge and written with six decimals.
- **Related faults Claude Code found while making the changes:** rotating or flipping a photo with another app's crop that reaches past the edge failed, a preset listed switched-off operations as ones it would apply, and removing the last tag or operation could move an unrelated field in the file.
- **Caught by the tests:** in the first version of the new crop code, a variable hid the photo's own size, and photos turned on their side were drawn wrong. It never left Claude Code's working copy.
- **All 465 edit files pass the new checker, and Seura reads every one,** read only.
