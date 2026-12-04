# Clean up's open questions

2026-12-04

Building Clean up's engine (M7 slice 4, #303), Claude Code found four things the spec left open and recommended an answer for each. Nevada chose them and asked the design session for its view. The design session agreed with all four and wrote them into CLN-1, CLN-2, CLN-4, and wireframes section 10:

1. Cloud-only edit files are read first, which downloads them (a few KB each), so they reach the local Recycle Bin and Put Back works.
2. A full reset removes all of Seura's own files, and the `Seura Photos` folder if nothing else is in it. On the Mac this is how Seura's data is removed before the app is deleted (CLN-5).
3. A full reset keeps edit files unless Edit files is ticked; Everything ticks and locks The cache.
4. The cache and Everything are for the whole library only.

The design session added three details. Removing the empty folder is a direct deletion, so rule 5 now names it, allowed only when the folder is empty at that moment. The full reset's confirmation says whether the edits, tags, and ratings stay. And the Welcome screen that follows a reset writes nothing until Get started (SET-1), so quitting there leaves nothing behind, which the Mac's removal depends on.
