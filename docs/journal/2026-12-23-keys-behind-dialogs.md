# Keys reached the photos behind a dialog

2026-12-23

Nevada, testing the focus ring on Windows, opened Export, clicked outside the dialog, and pressed a number: the selected photo got a star rating. Ctrl+Z took it back.

Dialogs have kept their keys to themselves since #120, but only while the focus was inside. A click beside the dialog, or on a blank part of it, took the focus away, and then every key went to the view behind: ratings, Undo, Delete, rotate, Enhance.

Now such a click leaves the focus where it was, as in the system's own dialogs. If the focus is lost some other way, keys still go to the dialog, so Esc closes it and Tab goes back into it.
