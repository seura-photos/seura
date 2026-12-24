; The installer's and uninstaller's own texts (ACC-5). What depends on numbers
; comes from the app's catalog instead (messages/en.ftl, uninstall-*), which
; knows plurals.

; Tauri's, for the parts of its template Seura keeps.
LangString appRunning ${LANG_ENGLISH} "{{product_name}} is running! Please close it first then try again."
LangString appRunningOkKill ${LANG_ENGLISH} "{{product_name}} is running!$\nClick OK to kill it"
LangString createDesktop ${LANG_ENGLISH} "Create desktop shortcut"
LangString failedToKillApp ${LANG_ENGLISH} "Failed to kill {{product_name}}. Please close it first then try again"
LangString installingWebview2 ${LANG_ENGLISH} "Installing WebView2..."
LangString silentDowngrades ${LANG_ENGLISH} "Downgrades are disabled for this installer, can't proceed with the silent installer, please use the graphical interface installer instead.$\n"
LangString webview2AbortError ${LANG_ENGLISH} "Failed to install WebView2! The app can't run without it. Try restarting the installer."
LangString webview2DownloadError ${LANG_ENGLISH} "Error: Downloading WebView2 Failed - $0"
LangString webview2DownloadSuccess ${LANG_ENGLISH} "WebView2 bootstrapper downloaded successfully"
LangString webview2Downloading ${LANG_ENGLISH} "Downloading WebView2 bootstrapper..."
LangString webview2InstallError ${LANG_ENGLISH} "Error: Installing WebView2 failed with exit code $1"
LangString webview2InstallSuccess ${LANG_ENGLISH} "WebView2 installed successfully"

; The uninstaller's page (CLN-5; wireframes, section 11).
LangString seuraTitle ${LANG_ENGLISH} "Uninstall ${PRODUCTNAME}"
LangString seuraSubtitle ${LANG_ENGLISH} "Choose what else to remove."
LangString seuraIntro ${LANG_ENGLISH} "This removes the program. Your photos are never touched. Also remove:"
LangString seuraEditFiles ${LANG_ENGLISH} "Edit files: your edits, tags, and ratings"
LangString seuraCache ${LANG_ENGLISH} "The cache: thumbnails"
LangString seuraCacheSize ${LANG_ENGLISH} "The cache: thumbnails ($SeuraCacheSize)"
LangString seuraOwnFiles ${LANG_ENGLISH} "Seura's settings, presets, and cache"
LangString seuraCounting ${LANG_ENGLISH} "Counting edit files…"
LangString seuraNotCounted ${LANG_ENGLISH} "Couldn't count the edit files. All of them go to the Recycle Bin."
LangString seuraEditFilesStay ${LANG_ENGLISH} "Your edits, tags, and ratings stay beside your photos. If you install Seura again, they'll be there."
LangString seuraExportFirst ${LANG_ENGLISH} "To keep edited copies, cancel, open Seura, and export them first."
LangString seuraOwnFilesGo ${LANG_ENGLISH} "Settings, presets, marks from reviews, and edit files Seura couldn't read go to the Recycle Bin."

; While it works, and afterwards.
LangString seuraRemoving ${LANG_ENGLISH} "Removing what you chose…"
LangString seuraFailed ${LANG_ENGLISH} "Seura couldn't remove everything you chose: $SeuraProblem.$\r$\n$\r$\nUninstall the program anyway? If you choose No, Seura stays installed, and you can try again."
LangString seuraNoAnswer ${LANG_ENGLISH} "its clean-up didn't finish"
LangString seuraLeft ${LANG_ENGLISH} "${PRODUCTNAME} was uninstalled, but some edit files were left beside your photos.$\r$\n$SeuraLeft$\r$\n$\r$\nTheir names end in .seura.json."
