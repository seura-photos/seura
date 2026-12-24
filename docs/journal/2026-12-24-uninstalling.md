# Uninstalling: what Claude Code found before building it

2026-12-24, slice 5 of M7 (CLN-5, #231, #275). Nothing is built yet: the questions below go to a design session.

- **Direct3D's folder can be identified (#231).** The folder's name is a hash, but its contents aren't secret: each file in it is an SQLite database with an `app_id` table holding the program's full path. On Nevada's PC, every `D3DSCache` folder names exactly one program, and one names the installed Seura. So the uninstaller can find Seura's by its path, without working out the hash. The format isn't documented by Microsoft, so a folder that can't be read, or that names anything else, has to be left alone.
- **Installing a new version by hand runs the old uninstaller.** Tauri's installer recommends "Uninstall before installing" when an older version is there, and it's already selected. The uninstaller it opens can't tell that from a real uninstall. Anything ticked by default there would be removed from someone who only wanted to update.
- **"Delete the application data" is misleading.** Tauri's uninstaller has that checkbox, but it only covers two hidden folders that Seura never uses (decision 0013), not the `Seura Photos` folder a user would think of.
- **The uninstaller can ask, but shouldn't do the work.** It can show a page of its own, but moving files to the Recycle Bin, and finding edit files in the library, is code the app already has and tests. Claude Code suggests that the uninstaller asks, then runs the installed app without a window to do it, before removing the app.
