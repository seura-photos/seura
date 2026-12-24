# What the Windows uninstaller asks

2026-12-24

Claude Code brought nine questions about uninstalling (#275, #231), each with a suggestion, and three findings: Seura's Direct3D cache can be identified by the path inside its files; installing a newer version by hand usually runs the old uninstaller first; and Tauri's "Delete the application data" covers only two folders Seura doesn't use.

The design session agreed with most of it and changed three things:

- **The cache is ticked at first.** Claude Code suggested nothing ticked, because an update by hand could reach the page. The design session chose instead to stop the installer from ever uninstalling an existing Seura, which removes that risk, and then not to leave gigabytes of thumbnails behind.
- **A failed clean-up asks before uninstalling.** The suggestion was to say so and uninstall still, but then there'd be no Clean up left to try again with.
- **The two hidden folders go to the Recycle Bin** if they ever exist, rather than being deleted.

Reading Tauri's template (2.12.1) for this showed two traps: its pre-uninstall hook runs before the check that the app is closed, and the "Delete the application data" checkbox also decides whether the installer's registry entries are removed.
