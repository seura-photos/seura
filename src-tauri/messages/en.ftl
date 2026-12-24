# Text the core shows itself: the macOS menu (ACC-4, ACC-5). Project Fluent;
# see https://projectfluent.org. English only in v1.

app-name = Seura Photos

menu-about = About Seura Photos
menu-notices = Third-Party Notices
menu-settings = Settings…
# The Settings window's title (SET-2).
settings-title = Settings
# In the About panel (SET-5), while the version is below 1.0.
about-early-build = An early build, before the beta.
menu-hide = Hide Seura Photos
menu-hide-others = Hide Others
menu-show-all = Show All
menu-quit = Quit Seura Photos
menu-file = File
menu-add-folder = Add Folder…
menu-show-in-finder = Show in Finder
menu-export = Export…
menu-copy-edits = Copy Edits
menu-paste-edits = Paste Edits…
# The Edit menu's submenu of presets to apply (PRE-4), and its note when
# there are none.
menu-presets = Presets
menu-no-presets = No Presets
menu-open-in-default-app = Open in Default App
menu-move-to-trash = Move to Trash…
menu-clean-up = Clean Up…
menu-close-window = Close Window
menu-edit = Edit
menu-undo = Undo
menu-redo = Redo
# The Edit menu's Undo and Redo name the Library's last action and how many
# photos it touched (BRW-11).
menu-undo-action =
    { $kind ->
        [rating] Undo Rating
        [rotateLeft] Undo Rotate Left
        [rotateRight] Undo Rotate Right
        [enhance] Undo Enhance
        [paste] Undo Paste Edits
        [preset] Undo Apply Preset “{ $tag }”
        [unmark] Undo Unmark
        [addTag] Undo Add Tag “{ $tag }”
       *[removeTag] Undo Remove Tag “{ $tag }”
    } ({ $count ->
        [one] 1 photo
       *[other] { $count } photos
    })
menu-redo-action =
    { $kind ->
        [rating] Redo Rating
        [rotateLeft] Redo Rotate Left
        [rotateRight] Redo Rotate Right
        [enhance] Redo Enhance
        [paste] Redo Paste Edits
        [preset] Redo Apply Preset “{ $tag }”
        [unmark] Redo Unmark
        [addTag] Redo Add Tag “{ $tag }”
       *[removeTag] Redo Remove Tag “{ $tag }”
    } ({ $count ->
        [one] 1 photo
       *[other] { $count } photos
    })
# In the Editor, they name the photo's last change by the label its edit
# file's history gives it, such as "Brightness" or "Rating" (EDT-9).
menu-undo-edit = Undo { $change }
menu-redo-edit = Redo { $change }
menu-cut = Cut
menu-copy = Copy
menu-paste = Paste
menu-select-all = Select All
menu-window = Window
menu-minimize = Minimize
menu-fullscreen = Enter Full Screen
