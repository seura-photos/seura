# 2026-12-23: Clean up, the dialog (M7 slice 4b, CLN-1 to CLN-4)

- **The dialog** follows wireframes section 10 and the answers of 2026-12-04. It opens from ⋯ (Windows), File (Mac), or any folder's right-click menu, which used to exist only for library folders and folders with folders in them.
- **A full reset happens without restarting the app.** The core forgets the library, settings, marks, and undo history, then the page loads again and finds the Welcome screen. Claude Code chose this over restarting the process: on Windows a new process would start while the old one's web view still held its folder in the cache.
- **Choices Claude Code made that the wireframes don't cover,** for the design session to look at:
  - Clean up is only for the Library. It's off with a photo open in the Viewer or Editor, or in a review, so nothing open writes an edit file just removed.
  - With only the cache chosen, the button says Clear the cache, since it's deleted, not moved to the Recycle Bin.
  - Cleaning up edit files clears the Library's undo history: those changes were to files now gone.
  - If a reset leaves some edit files where they are, a message says so before the Welcome screen.
- **The Welcome screen now writes nothing until Get started (SET-1).** It used to save an empty index and its README. The Mac's Settings window and menu commands also do nothing there now, since they could save settings.
- **A safety test caught a mistake.** A folder whose photos are all in its subfolders found no edit files, so Claude Code matched folders by path instead. Its first version would also have accepted a folder *above* the library and cleaned everything in it. The dialog can't send one, but the test from slice 4a failed at once, and the core now refuses it.
- **The cache's README is brought up to date** when an update changes its text (#308).
- **Tried in the real app on Windows,** on a scratch library: each scope, clearing the cache, a reset keeping the edits, and one removing them. Photos were unchanged byte for byte, a file of the user's in the `Seura Photos` folder stayed, and after a reset that kept the edits, adding the folder again brought the ratings back.
- **The Mac session's test of the pull request found one failure: a full reset that also removed edit files left a thumbnail behind,** in 4 of 4 runs, and so the `Seura Photos` folder too. Everything else it tried passed, with Nevada opening photos and checking the Trash in Finder. The run on Windows had missed it.
  - **The cause,** which the Mac session worked out from the code: removing an edit file tells the grid to ask for new thumbnails, about 100 ms later. The reset had by then started the new library's workers but not yet emptied the index, so they were given a photo of the old library and wrote its thumbnail where the cache had just been removed.
  - **The fix, Claude Code's:** the reset empties the index and changes the workers in one step, under the index's lock, and every place that queues thumbnails now holds that lock until the workers have them. Old photos can only reach the old workers, which the reset waits for.
  - **A test** asks for thumbnails nonstop during 50 resets. It fails with either half of the fix taken out.
