# Uninstalling: what Claude Code found before building it

2026-12-24, slice 5 of M7 (CLN-5, #231, #275). Nothing is built yet: the questions below go to a design session.

- **Direct3D's folder can be identified (#231).** The folder's name is a hash, but its contents aren't secret: each file in it is an SQLite database with an `app_id` table holding the program's full path. On Nevada's PC, every `D3DSCache` folder names exactly one program, and one names the installed Seura. So the uninstaller can find Seura's by its path, without working out the hash. The format isn't documented by Microsoft, so a folder that can't be read, or that names anything else, has to be left alone.
- **Installing a new version by hand runs the old uninstaller.** Tauri's installer recommends "Uninstall before installing" when an older version is there, and it's already selected. The uninstaller it opens can't tell that from a real uninstall. Anything ticked by default there would be removed from someone who only wanted to update.
- **"Delete the application data" is misleading.** Tauri's uninstaller has that checkbox, but it only covers two hidden folders that Seura never uses (decision 0013), not the `Seura Photos` folder a user would think of.
- **The uninstaller can ask, but shouldn't do the work.** It can show a page of its own, but moving files to the Recycle Bin, and finding edit files in the library, is code the app already has and tests. Claude Code suggests that the uninstaller asks, then runs the installed app without a window to do it, before removing the app.

**Built the same day, before the design's answers,** with Nevada's agreement, since neither part depends on them. Nothing in the app or the installer uses either yet.

- **Finding Direct3D's folder.** Claude Code wrote a small read-only reader for the one value needed, rather than add an SQLite library for it. It's strict: a folder counts only if every file in it is expected and every database names the program. It found the right folder on Nevada's PC. Deleting it waits for the design session, since CLAUDE.md's rule 5 doesn't list it.
- **Clean up without a window:** `seura-photos --uninstalling count`, or `remove` with what to remove. It uses the app's own Clean up code, and saves nothing. With the app closed, it can also remove the web view's folder at once, which the app itself can only do at the next launch. An argument it doesn't know means nothing is removed.
- **A gap in Clean up, found by a faulty test (#325).** The test's photos weren't real JPEGs, so the library didn't take them for photos, and their edit files were neither counted nor removed. The same would happen beside a damaged photo.

**Finished the same day,** once Nevada had agreed with the design session's answers (#324).

- **The page is a changed copy of Tauri's installer template,** since hooks can't replace a page. It has to be compared with Tauri's again whenever the Tauri CLI is updated; the copy says so, and marks each change. The page and its work are in a file of their own.
- **The uninstaller only asks and shows.** The app counts and removes, and answers in a report in the uninstaller's temporary folder, in UTF-16 so any language's text and any reason from Windows arrive whole. The sentences with numbers come from the app's catalog, which knows plurals.
- **If edit files can't go, the settings stay too.** The settings say where the library is, so removing them first would leave nothing to try again with after choosing No. Claude Code found this while building; the first version had removed them. If the user uninstalls anyway, what can go does.
- **A slow test showed a mistake.** With settings that can't be read, counting waited its full 10 seconds for an answer that was never coming.
- **Tried with real installs,** as a separate program with its own name, folder, and registry entries, on scratch libraries, so Nevada's installed 0.5.1 and real library weren't involved: the page's choices, everything chosen, silent, passive, and update, an edit file locked by another program (No, then Yes), a library folder that was gone, and after the app had really run and exported. Each left exactly what it should. Direct3D's folder for the test program was found and removed, and no other.
- **Left open by the test script:** one finished uninstaller window, which Nevada noticed. The script now closes what it opened even when a step fails.
- **Not built yet:** removing a leftover update installer, which comes with the updater (slice 2), since nothing downloads one so far.
- **If the settings can't be read,** the page says what the design gives for a failed count, "All of them go to the Recycle Bin", but the library isn't known, so none can. The uninstaller then says so and asks before going on.
