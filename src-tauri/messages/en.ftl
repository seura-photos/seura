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

# The Windows uninstaller's page (CLN-5), where it depends on what's found.
# Its other texts are in the installer's own language file,
# windows/messages/English.nsh. What edit files' box would do:
uninstall-photos-losing =
    { $count ->
        [one] 1 photo will lose its edits, tags, or rating.
       *[other] { $count } photos will lose their edits, tags, or ratings.
    }
uninstall-edit-files-go =
    { $count ->
        [one] 1 edit file goes to the Recycle Bin.
       *[other] { $count } edit files go to the Recycle Bin.
    }
uninstall-no-edit-files = There are no edit files to remove.
uninstall-orphans-go =
    { $count ->
        [one] 1 of them is for a photo that was moved, renamed, or deleted.
       *[other] { $count } of them are for photos that were moved, renamed, or deleted.
    }
uninstall-not-connected-stay =
    { $count ->
        [one] 1 more is on a drive that isn't connected, so it'll be left.
       *[other] { $count } more are on a drive that isn't connected, so they'll be left.
    }
# The same, when no others would go.
uninstall-only-not-connected-stay =
    { $count ->
        [one] 1 edit file is on a drive that isn't connected, so it'll be left.
       *[other] { $count } edit files are on a drive that isn't connected, so they'll be left.
    }
# Edit files left, a line for each reason, in the words Clean up uses.
uninstall-read-only =
    { $count ->
        [one] 1 edit file is in a read-only folder, so it's left as it is.
       *[other] { $count } edit files are in read-only folders, so they're left as they are.
    }
uninstall-no-trash =
    { $count ->
        [one] 1 edit file is on a drive with no Recycle Bin, so it's left as it is.
       *[other] { $count } edit files are on a drive with no Recycle Bin, so they're left as they are.
    }
uninstall-not-connected =
    { $count ->
        [one] 1 edit file is on a drive that isn't connected, so it's left as it is.
       *[other] { $count } edit files are on a drive that isn't connected, so they're left as they are.
    }
uninstall-failed =
    { $count ->
        [one] 1 edit file couldn't be moved to the Recycle Bin.
       *[other] { $count } edit files couldn't be moved to the Recycle Bin.
    }
# Why the clean-up failed. Each ends a sentence that adds its own period.
uninstall-problem-edit-files =
    { $count ->
        [one] 1 edit file couldn't be moved to the Recycle Bin ({ $reason })
       *[other] { $count } edit files couldn't be moved to the Recycle Bin ({ $reason })
    }
uninstall-problem-unknown = no reason given
uninstall-problem-own-files = its settings and presets couldn't be moved to the Recycle Bin ({ $reason })
uninstall-problem-cache = the cache couldn't be deleted ({ $reason })
uninstall-problem-settings = its settings couldn't be read ({ $reason })
# Sizes, such as "1.2 GB".
size-bytes =
    { $count ->
        [one] 1 byte
       *[other] { $count } bytes
    }
size-kb = { $size } kB
size-mb = { $size } MB
size-gb = { $size } GB
size-tb = { $size } TB
