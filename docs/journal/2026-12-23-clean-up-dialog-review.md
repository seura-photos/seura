# Clean up's dialog: the design session's review

2026-12-23

Claude Code built Clean up's dialog (#309) and asked the design session to look at six choices the wireframes didn't cover. The design session agreed with all six, with one narrowing: cleaning up only orphaned edit files needn't clear the Library's undo list, since no photo changed.

Reading the code to answer turned up two gaps, both about edit files left behind without a word:

- **Orphans were missed.** Seura's index drops a folder once no photos are left in it, so orphaned edit files there were never found, though a folder whose photos were all moved elsewhere is the likeliest place for them. And the whole-library scope skipped orphans on purpose, so someone removing all of Seura's files would have left some.
- **Drives that aren't connected.** The preview counted their edit files as going, and afterwards nothing said they'd stayed.

The design session also corrected its own wireframe: a box called "Everything" that leaves edit files alone says the wrong thing, so it's now "Reset Seura".

These came from reading the code, not from running the app.
