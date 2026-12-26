# Seura Photos — Wireframes (v1)

Status: approved · Last updated: 2026-10-27

The wireframes live on a design canvas in the project owner's Claude account. This document records what they establish, screen by screen, so the decisions are available in the repository. They define layout and flow only; visual styling (color, type, iconography) comes later. Requirement IDs refer to the [functional spec](../functional-spec.md); flows are in [user-flows.md](user-flows.md).

All screens were drawn at 1280×800 logical pixels, somewhat taller than the smallest window, 1280×640 (DSP-2), plus one Library at 1920×1080 to show how extra space is used (DSP-3).

## Shared structure

- **Toolbar** (52 px) across the top of every view; **status bar** (28 px) at the bottom of the Library and Viewer. On Windows, the toolbar ends with a ⋯ button (32 px, quiet style, tooltip and accessible name "More"), opening a small menu of app-wide commands: About Seura Photos now, and Settings… and Clean up… once they're built (ACC-4). On macOS these are in the menu bar, and there's no ⋯.
- **About** (Windows; SET-5): a small dialog: the mark and "Seura Photos"; the version on its own line ("Version 0.3.0"), selectable, with Copy beside it; for 0.x, "An early build, before the beta."; links to seuraphotos.app, the GitHub project, and the Apache 2.0 license; OK. On macOS, the system's About panel shows the same.
- **Sidebar** (232 px by default; 260 px at 1920 wide): FOLDERS tree, then TAGS tree, each row with a count. The FOLDERS heading has an Add folder button (+, 32 px, accent color) at its right and stays in view while the tree scrolls. A link at the end of the tree scrolled out of sight with many folders, and a button pinned to the bottom of the sidebar would end up below TAGS. TAGS can follow the same pattern if tags get an add action (Nevada, 2026-10-22). A name that doesn't fit ends with "…" and shows in full in a tooltip. Each heading also has a Collapse all button (Lucide "chevrons-down-up", 32 px, quiet style, tooltip and accessible name "Collapse all"), to the left of FOLDERS' +; it's disabled when nothing but the way to the selection is open (LIB-2, TAG-5).
- **Resizable sidebar** (Nevada, 2026-10-23; #74): drag the divider between the sidebar and the grid, from 180 to 400 px. 180 fits the FOLDERS heading with its + and a couple of levels, even with text 40% longer (ACC-7); 400 still leaves the grid 600 px, three columns at the default thumbnail size, in a 1280-wide window (DSP-2). The width is remembered; until the user drags it, the default follows the window as above. At rest the divider is the existing 1 px border; its grab area is 8 px wide, centered on it. On hover and while dragging, the resize cursor shows and the line becomes 2 px in the accent text color, with the tooltip "Drag to resize. Double-click to reset." Double-click resets the default. From the keyboard it's a focusable separator ("Sidebar width", with its value), in the Tab order between the sidebar and the grid, showing the same 2 px line and the focus ring: ← → move it 16 px, Home and End go to the minimum and maximum, and Enter resets it. The Info panel stays a fixed width.
- **Selected row** in either tree: the accent-subtle fill, a 3 px bar on its left edge and the text and icon in the accent text color, so the selection shows at well over 3:1 in both modes (the fill alone is about 1.1:1).
- **Info panel** (280 px; 320 px at 1920 wide), always shown in Library and Viewer: preview, file name, date (date modified when there's no date taken), size, camera, lens, exposure, location, edit state with Revert, rating stars, tag chips with Add tag.
- Dark surround (#2b2d30 in the wireframes) behind photos in the Viewer, Editor, and Review, so photos aren't judged against a bright frame.
- Control sizes are fixed across window sizes; only photo areas and panel widths grow.

## 1. Welcome (SET-1, SET-4)

A single centered card: title; two sentences (what the app does; originals are never changed and edits live beside each photo); "Which folders hold your photos?" with Pictures pre-checked and Add another folder; a cloud-sync note for the cache when relevant; "Check for updates automatically," checked; Get started (44 px, bottom right).

## 2. Library (LIB-*, BRW-1–10, REV-1)

- **Toolbar:** app name; search; Review; then, on the right, the selection's quick fixes (rotate left, rotate right, Enhance), Edit (primary), Export.
- **Review banner** above the grid when new photos are found: "12 new photos in Summer. Sort through them one at a time?" with Review and Not now (REV-1).
- **Marked photos** (REV-6) show dimmed with a red outline, as in the review.
- **Update notice** (SET-4, INT-6), at the bottom of the sidebar, the folders and tags scrolling above it. A line above separates it; no fill color, and no main button, so it stays quiet. Text first, then its buttons on the line below, at the left, wrapping when the sidebar is narrow. It takes at most half the sidebar, and scrolls beyond that. It keeps one height through all its states, so its buttons don't jump, except "Couldn't install", whose three buttons need a row more; keeping that row free all the time would leave a gap in the others:
  - "Seura Photos 0.6.1 is available." What's new (a link, with the external-link icon, to that version's release notes in the browser), Install, Not now.
  - "Downloading Seura Photos 0.6.1… 43%" Cancel, which goes back to the first state.
  - "Seura Photos 0.6.1 is ready. Seura will close and open again." Restart now, Later. Later hides the notice until the next launch; Settings still has Restart now. While something is under way, Restart now is off, and its tooltip says why: "After the export finishes", "After the review finishes", or "After the changes to your photos finish". It ignores clicks for its first 0.6 seconds, since it appears where Cancel was. If the last change can't be saved: "Seura didn't restart, because your last change couldn't be saved."
  - "Couldn't download Seura Photos 0.6.1: there's no internet connection." Try again, Not now. "The download couldn't be verified, so it wasn't installed." Try again, Not now. "Couldn't install Seura Photos 0.6.1: [reason]." Try again, Get it from the website, Not now.
- **Folder header row:** name, path, count; then Filter, sort, and thumbnail size on the right. Where the photo area is narrow for the text size (below about 40rem, so at 1280 px wide with text at 125% or more), the controls go on a second line of their own, still in the same order and against the right edge, so Filter's count grows to the left and moves nothing (INT-7). What decides is the photo area's width against the text size, never the folder's name or the filters, so choosing a folder or setting a filter doesn't add or remove a line; a long path is cut short instead, then a long name, and the count always shows whole. If the second line is still too narrow, as at 200%, the controls wrap again and get narrower, and below 14rem the heading's side padding halves to 0.75rem. Nothing goes into a menu: Filter, sort, and size stay one click away (#318).
- **Filter controls** (FND-1), under the heading when Filter is open, always on two lines: Rating, Tags and Edits; then Taken from and to. At the default window size in English, the five controls on one line measured about 970 px against about 880 available, so they wrapped (#118). Two fixed lines keep the area's height the same as the window or the sidebar is resized (Nevada, 2026-10-28). The Tags control is at most 200 px wide, with a long tag cut off with "…" and shown in full in its list and tooltip. Where a line still doesn't fit, as with longer translated text (ACC-7) or a narrow window, it wraps rather than clipping anything.
- **Notice bar** pinned to the bottom of the Info panel, the details scrolling above it, for problems with the selected photos' files (flow 11; INT-6). The panel's width less its padding: icon and text, then the button on its own line below, at the left. Two are stacked, the more serious first.
- **Message** near the bottom of the photo area, centered, for the last action's result: "Added. Scanning for photos…", "Moved 3 photos to the Recycle Bin.", "Undid rating on 5 photos" (INT-6).
- **Grid:** square cells, photos letterboxed inside; selected cell outlined in the accent color. Badges: edited (bottom left), rating (bottom right), unreadable edit file (top left, red), and a small cloud (top right, Lucide "cloud", in the same dark pill as the other badges) on a photo that's only in the cloud, with the tooltip and accessible name "In the cloud" (LIB-9). While the cell is hovered, the cloud moves just below the hover buttons, which take its place. Downloaded photos in synced folders show no cloud badge. A tile with no thumbnail at all still says "In the cloud" instead, as now. Hovering a cell shows rotate left, rotate right, and Enhance (32 px) on the photo (BRW-10, INT-5).
- At 1920×1080: 7 columns of ~175 px thumbnails instead of 5 of ~140 px; same controls.

## 3. Review (REV-*)

- **Header:** Exit review; title; "5 of 12" with a progress bar.
- **Photo:** as large as fits, on the dark surround. Below it, one line: file name, date, rating, tags, and "Enhanced" when applied.
- **Action bar** (64 px tall), ordered from least to most likely so the pointer moves right through the flow (INT-5): Back · rotate left · rotate right · Edit · Tag · Mark to delete · Enhance · five 44 px stars · Next (112 px, primary). Each shows its key (`[`, `]`, `E`, `T`, `X`, `A`, `1`–`5`).
- **Marking:** the button reads "Mark to delete," becoming "Marked ✓"; the photo dims with a red outline and a banner, "Marked for deletion · deleted only when you finish · X to unmark" (REV-4).
- **Summary:** counts of rated, edited, tagged, and marked for deletion (REV-5); a sentence that everything is saved and nothing is deleted yet; Move N marked photos to the Recycle Bin…; Export photos rated 4★ or more; Back to the Library.

## 4. Viewer (BRW-5, BRW-6, BRW-10)

- **Toolbar:** back to the folder; file name; "37 of 214"; zoom group (−, Fit, 100%, +); rotate left and right; Enhance; Edit (primary); Export.
- **Photo** centered on the dark surround, with 48 px previous and next buttons at the edges.
- **Info panel** as in the Library, plus the folder as a link.
- **Notice bar and message** as in the Library: the notice bar in the Info panel, so neither the photo nor the arrows move, and the message near the bottom of the photo area, over the photo.
- **Status bar:** zoom level and the main keys only.

## 5. Editor (EDT-*, PRE-*)

- **Toolbar:** file name, "Edits saved automatically," undo, redo, the zoom group (−, Fit, 100%, +) as in the Viewer, Copy edits, Export. No Done here. Copy edits, Export, and the presets section arrive with M5; until then they're left out, not shown disabled.
- **Tool panel** (300 px, right), in process order (INT-3). Its first row is pinned at the top and Revert is pinned at the bottom; the sections between them scroll, with a soft shadow at the scrolling area's top or bottom edge when there's more to see:
  1. Hold to compare · Done (44 px each, first row, where the pointer works), pinned at the top
  2. Enhance (40 px, prominent)
  3. Crop and straighten
  4. Rotate left, rotate right, flip horizontal, flip vertical
  5. LIGHT: brightness, contrast, highlights, shadows
  6. COLOR: temperature, tint, saturation
  7. EFFECTS: black and white, sepia, vignette as on/off buttons; each one's strength slider appears only when it's on (INT-4)
  8. RED-EYE: Fix red-eye… (R), with "1 correction" or "3 corrections" beside it once there are any (INT-4)
  9. PRESETS: list, then "Save current edits as a preset…"
  10. Revert to original… (last, styled as cautionary), pinned at the bottom in a footer about 60 px tall, so it never needs scrolling to
- **Revert's confirmation** (EDT-10) opens upward: Cancel takes the button's place, under the pointer and focused; above it, the question (with the note about other apps' edits when there are any) and the red Revert, in a card over the bottom of the scrolling area. From the top: question, Revert, Cancel. The panel never scrolls on its own, and nothing appears below the window. Esc or a click outside the card cancels.
- **Photo** on the dark surround with a **filmstrip** (84 px) beneath; the current photo outlined.
- **Zoom** (EDT-1): as in the Viewer. Dragging pans unless red-eye is active; then Space-drag pans. Crop and straighten show the whole photo. Compare keeps the zoom and position; the filmstrip returns to Fit.
- Sliders show signed whole numbers (EDT-5): "+12", "0", "−30"; brightness on the same scale, 25 to a stop. Temperature and tint name their ends under the track: Cool and Warm, Green and Magenta. Double-click resets.

## 6. Crop and straighten (EDT-2, EDT-3)

- **The frame:** the oriented photo's own rectangle, always at Fit, with the photo turned by the straighten angle inside it (the edit format's crop frame). Parts of the photo turned past the frame aren't shown, since no crop can reach them; the frame's uncovered corners are the dark surround. The crop box stays upright and the photo turns under it, as in Lightroom. The area outside the box is darkened, and rule-of-thirds lines show inside it the whole time.
- **The box:** dragging a corner resizes, keeping the ratio if one is set; dragging an edge resizes that side (Freeform) or both sides about the middle (with a ratio); dragging inside moves it. The box can't leave the turned photo: a drag slides along the edge instead of uncovering a corner. It can't be smaller than 16 × 16 pixels of the photo. From the keyboard, the box and its four corners are focusable in turn; the arrow keys move the focused one by one screen pixel, ten with Shift.
- **The label** shows the ratio and the result in the photo's own pixels: "3:2 · 3720 × 2480", or "Freeform · 3720 × 2481".
- **Choosing a ratio** sets the largest box of that ratio, centered where the current box is, that fits inside the turned photo. Landscape and Portrait swap it the same way; they start set from the photo's own shape and are disabled for Freeform and 1:1. Original is the photo's own width and height, stored reduced ("4:3", "375:211"); a stored ratio equal to the photo's own shows as Original on reopening.
- **Straighten slider:** −45° to +45° in 0.1° steps, shown as "+2.4°"; arrow keys step 0.1°, 1° with Shift; double-click resets to 0. While the angle changes, the box shrinks about its center only as much as it must, and grows back toward the box the user set (EDT-3).
- **Rotate and flip** still work in crop mode from the keys (`[` `]`), the box turning with the photo (EDT-4). No buttons are added.
- **Header and filmstrip:** crop mode's header replaces the Editor's toolbar, and the filmstrip is hidden. Compare isn't available in crop mode.
- **Undo inside crop mode** steps back through the changes made since it opened (box, ratio, angle, Reset). Reset crop sets the whole photo, angle 0, and Original.
- **Done** (or Enter) saves the crop and angle as one change in the photo's history, labeled "Crop", or "Straighten" when only the angle changed. **Cancel** (or Esc) leaves everything as it was when crop mode opened. Leaving the Editor or the photo any other way while crop mode is open counts as Done, so the work isn't lost, as everywhere else in the Editor (EDT-11).
- **Panel:** aspect ratios (Original, Freeform, 1:1, 4:3, 3:2, 16:9, 5:4) as a 3-column grid; Landscape or Portrait; Straighten slider with its value and a note that the crop shrinks so no corners show; Reset crop; Cancel and Done at the bottom right. Enter applies, Esc cancels.

## 6b. Red-eye mode (EDT-7)

- **A mode, like crop.** "Fix red-eye…" or R opens it. The header becomes "Fix red-eye · file name · Enter to apply · Esc to cancel", and the filmstrip is hidden. The zoom stays as it was and can be changed in the mode, since zooming in is how small eyes are reached; Space-drag, the wheel, and the trackpad pan (EDT-1). Compare isn't available.
- **The panel** is replaced by a short instruction ("Click each red eye, or drag across it. Drag a circle to move it."), the count ("3 corrections", adding "1 outside the crop" when some are), Remove all, Cancel, and Done.
- **The photo** shows as edited (cropped, turned, straightened), with each correction drawn where its eye is. A correction outside the crop is kept, unseen, until the crop shows it again.
- **Adding:** a click makes a circle there; a drag makes one centered where it started, with its edge at the pointer. A click's circle is a fixed size on screen (about 24 px across), not a fraction of the photo, since the user zooms until the eyes are a workable size; `[` and `]` make the next click's circle smaller or larger, as for a brush in Lightroom and Photoshop. The circle being drawn shows as an outline, and the correction shows at once.
- **Changing:** each circle is a thin outline with a handle on its edge. Dragging inside moves it; dragging the handle resizes it. Clicking a circle selects it, with a small × beside it; Delete or Backspace removes it. A click away from every circle adds one. From the keyboard, Tab goes through the circles; the arrow keys move the focused one by a screen pixel (ten with Shift), `[` and `]` resize it, and Delete removes it. (`+` and `−` stay zoom, as everywhere.)
- **Done** (or Enter) saves one change in the history, "Red-eye"; **Cancel** (or Esc) discards; leaving any other way counts as Done, as in crop mode. Ctrl+Z steps through the mode's own changes. Remove all needs no confirmation, since Cancel and undo bring the circles back.
- **At most 64 corrections** per photo (the edit format's limit); at the limit, the instruction says so and a click adds nothing.

## 7. Tag picker (TAG-3)

- A popover anchored beside the selection (or the Add tag control), with a pointer to it (INT-5).
- Title "Tag 3 photos" and the key hints; chips for tags already added, each with ×; a text field; the list of existing tags with counts, filtered as the user types, first match highlighted; "Create tag "…"" above them whenever the text isn't already a tag, highlighted only when nothing matches (TAG-3).

## 8. Export (EXP-*)

- A modal over the dimmed Library: Save to (path and Choose…); Format (JPEG with quality, or PNG) beside Size (Original, 2048, 1600, 1024, Custom px); Details (Remove location data; Include tags and rating as keywords); a sentence that originals aren't changed and names that are taken get a number; Cancel and Export.

## 9. Settings (SET-2)

- **One page, no tabs,** in SET-2's order, each section with a small heading; changes apply at once. macOS: a window (Cmd+,), with no buttons, as Mac settings are. Windows: a dialog (Ctrl+,, or ⋯ → Settings…) with Close, its title 1rem above the first section, as in Export.
- **Library folders:** the list, with each folder's photo count; Add folder… and Remove (removing a folder only stops showing it: its photos and edit files are untouched, and the confirmation says so).
- **Cache:** where it is and how big; Move… (with progress) and Clear (with a confirmation saying it's rebuilt automatically).
- **Seura's folder:** where it is (`Seura Photos` in the home folder), with Open folder.
- **Export defaults:** format and quality, size, remove location data, include tags and rating, the same controls as the Export dialog.
- **Updates:** the checkbox "Check for updates automatically"; then Check now, with one line beside it that changes in place: "Not checked yet", "Last checked today at 9:41" (then "yesterday at 9:41", then the date and time), "Checking…", "You have the latest version. Last checked today at 9:41", "Seura Photos 0.6.1 is available", or "Couldn't check: " with the reason: "there's no internet connection", "the server didn't answer", or "the server gave an answer Seura can't use". Below it is room for the update's own buttons: What's new and Install, then the same states as the Library's notice, which the two share. Not now and Later aren't here, since they only hide that notice. Check now stays where it is throughout and is off while checking, so a second click on it can never land on Install (INT-7).

## 10. Clean up (CLN-1 to CLN-5)

- **A dialog,** from File → Clean up on macOS, ⋯ → Clean up on Windows, or a folder's right-click menu (which starts with that folder chosen).
- **Only in the Library:** off while a photo is open in the Viewer or Editor, or in a review.
- **Scope** at the top: This folder (with "Include subfolders", unticked at first, as the grid shows only the folder's own photos), The whole library, or Only edit files whose photos are gone. With no folder selected, the first is off and reads "This folder (select one in the sidebar first)". Opened from a folder's menu it starts on that folder, otherwise on the whole library.
- **What to remove,** checkboxes, none checked at first: Edit files; The cache; Reset Seura (a full reset: all of Seura's own files, CLN-2), labeled "Reset Seura: remove its settings, presets, and cache, and start again". The choices that don't apply to the scope are disabled: This folder offers Edit files only; The whole library offers all three; Only edit files whose photos are gone offers Edit files only, already ticked. Ticking Reset Seura ticks The cache and locks it; Edit files stays its own box, unticked unless the user ticks it.
- **Preview,** updating as the choices change: how many edit files, how big the cache, and above all how many photos will lose their edits, tags, or ratings. Where they apply:
  - "3 of these edit files are for photos that are gone. If you moved or renamed those photos, their edits, tags, and ratings are in these files." (With only orphans chosen: "If you moved or renamed these photos, their edits, tags, and ratings are in these files.")
  - "12 edit files are on a drive that isn't connected, so they'll be left as they are."
- **Buttons:** Export edited photos first… on the left; Cancel and the main button (danger style, disabled until something is chosen) on the right. Cancel has the focus. The main button says what it does: Move to Recycle Bin (Trash on the Mac) for edit files alone; Clear the cache for the cache alone, since it's deleted, not moved; Clean up for both; and Reset Seura… when that's ticked, since it asks once more.
- **A full reset** asks once more: "Seura will forget your library and settings and start again with the Welcome screen. Your photos aren't touched." Then, with Edit files unticked, "Your edits, tags, and ratings stay beside your photos.", or, ticked, "Your edits, tags, and ratings go to the Recycle Bin" (Trash on the Mac). Then it does.
- **What was left:** the message afterwards counts the edit files that stayed and why (read-only folder, no Recycle Bin, macOS's refusal, drive not connected). After a full reset, a dialog says so before the Welcome screen: "Seura was reset, but some things were left".

## 11. Uninstalling on Windows (CLN-5)

One page in the uninstaller, in place of Tauri's confirmation page, with standard Windows controls. Its texts are in the installer's language file or the app's catalog, not in the script (ACC-5).

- **Title:** "Uninstall Seura Photos". **Under it:** "Choose what else to remove."
- **First line:** "This removes the program. Your photos are never touched. Also remove:"
- **Checkboxes:**
  - ☐ "Edit files: your edits, tags, and ratings"
  - ☑ "The cache: thumbnails (1.2 GB)"
  - ☐ "Seura's settings, presets, and cache". Ticking it ticks the cache and locks it, as in Clean up.
- **Preview,** below, in a space that fits its longest text so nothing moves (INT-7), one line for each that applies:
  - Edit files unticked: "Your edits, tags, and ratings stay beside your photos. If you install Seura again, they'll be there."
  - Edit files ticked: "240 photos will lose their edits, tags, or ratings. 251 edit files go to the Recycle Bin." Then, where they apply, "11 of them are for photos that were moved, renamed, or deleted." and "12 more are on a drive that isn't connected, so they'll be left." Always: "To keep edited copies, cancel, open Seura, and export them first."
  - Settings ticked: "Settings, presets, marks from reviews, and edit files Seura couldn't read go to the Recycle Bin."
- **While counting:** "Counting edit files…", with Uninstall off. After 10 seconds, or if counting fails: "Couldn't count the edit files. All of them go to the Recycle Bin.", and Uninstall is on.
- **Buttons:** Uninstall and Cancel.
- **If the clean-up fails,** before the program is removed: "Seura couldn't remove everything you chose: [reason]. Uninstall the program anyway? If you choose No, Seura stays installed, and you can try again." Yes and No; No is the default.
- **If edit files were left,** before the uninstaller closes: "Seura Photos was uninstalled, but some edit files were left beside your photos." Then a line for each reason, with Clean up's words, and "Their names end in .seura.json."

## 12. Large text in a small window (DSP-2, ACC-3)

In a small window, text at 150% or 200% leaves the space of a much smaller window. These rules decide what gives way. Each depends only on the window's size and the text size, never on what's selected, set, or typed, so nothing moves while someone works (INT-7). The widths in rem were measured in the app at 1280×720, in English and pseudo-translated, at 100%, 125%, 150%, and 200%, and checked at 1280×640.

**In every view**

- **Photos don't grow with the text.** Thumbnails, the filmstrip's photos, and Export's previews keep their size in pixels; only the text beside them grows.
- **Large buttons don't either, once they're large enough.** Anything already 44 px or more keeps its size until its text or icon needs more.
- **On a thumbnail,** the quick fixes stop growing at 44 px, and below 50rem the edited badge sits above the stars, not beside them.
- **One line for each toolbar.** Height is scarcer than width, so a toolbar never takes a second line. It gives way in this order: text that can be cut short with "…"; then the search box, down to 10rem; then words, leaving icons. A button that loses its word keeps it as its tooltip and accessible name, and shows its key if it did before. The main button (Edit, Next, Done) always keeps its word.

**Side panels**

- **The Library's sidebar** takes at most 22% of the window by default, and at most 32% when the user has widened it. The chosen width is kept and comes back when there's room.
- **The Info panel** takes at most 28%, in the Library and the Viewer.
- **The Editor's tool panel** takes at most 36%. Hold to compare and Done go one above the other when they don't fit side by side, Done first.
- Text in panels wraps, and names of folders and tags, on chips too, are cut short with a tooltip. Below 50rem, Crop's ratios are in two columns instead of three. At 1280 px, 100%, nothing changes.

**The Library, when the window is short** (less than 38rem tall, so at 1280×720 or 1280×640 with text at 125% or more, and never at 100%; at 32rem, first chosen, photos got 21% of the window at 125% with the filters open)

- The review banner, the folder heading with its controls, and the filters scroll away with the photos, instead of staying above them. The scroll starts at the top when a folder is opened, so they're seen first.
- While filters are set, the status bar, which never scrolls, shows "3 of 214 photos · Clear filters", so they're still visible and cleared in one click (FND-1).
- In a taller window they stay in place, as now.

**Toolbars.** The app's name goes below 60rem, and words below 50rem.

| View | Gives way, in order |
| --- | --- |
| Library | The app's name (the mark stays); the search box; the words on Export, Enhance, and Review. Edit keeps its word |
| Viewer | The file name; the word on the back button; the words on Export and Enhance. Edit keeps its word |
| Editor | The file name; "Edits saved automatically", which becomes a check mark with that tooltip; the words on Copy edits and Export |

**Review**

- **Header:** the title is cut short, then the progress bar narrows, and below 6rem it's left out. "5 of 12" and Exit review always show.
- **Action row,** narrower than 62rem: Back, Edit, Tag, and Enhance show their icon and key without the word. Below 50rem, Mark to delete does too, with its red icon, and "Marked ✓" becomes the filled icon; the banner on the photo still says it in words (REV-4). The stars narrow to 2rem but never below 44 px.
- The order never changes, and Next is always whole, at the right end. If the row still doesn't fit, as with a long translation at 200%, the stars and Next go on a second line together, against the right edge.
