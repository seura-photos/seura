# 0013. Data the web view and operating system keep on their own

Status: Accepted · 2026-10-18 · Paths updated by [0015](0015-app-data-in-home-folder.md): read `Documents/Seura Photos` below as `~/Seura Photos`.

Clarifies CLAUDE.md rule 2 and decision 0005; supersedes neither.

## Context

Rule 2 says Seura writes only beside photos (edit files), to `Documents/Seura Photos`, to the cache location the user chose, and to export destinations, and never to hidden app-data folders. The first run of the scaffolded app (M1 slice 1) broke that without any Seura code asking for it: the web view runtime kept its own data, 79 MB in 286 files, in `%LOCALAPPDATA%\app.seuraphotos.desktop\EBWebView` on Windows. On macOS, WKWebView keeps website data under `~/Library` by default.

That data belongs to the web view (WebView2 on Windows, WKWebView on macOS), not to Seura. The two platforms differ in how far it can be controlled:

- **WebView2** lets the app choose the data folder (`data_directory`) and run InPrivate, which keeps no profile data between runs. It still needs a data folder.
- **WKWebView** offers no data folder setting. It can run with a non-persistent data store, which keeps website data in memory only.

## Decision

1. **Seura's own data never goes in hidden folders.** No exceptions: settings, presets, the cache, and anything Seura writes deliberately follow rule 2.
2. **Data the operating system or web view runtime keeps on its own is minimized, documented here, and removed by the uninstaller where possible.**
3. **Both platforms run the web view incognito** (Tauri's `WebviewWindowBuilder::incognito(true)`): InPrivate in WebView2, `WKWebsiteDataStore.nonPersistentDataStore` in WKWebView. As a result, the UI never relies on browser storage (`localStorage`, IndexedDB, cookies); anything that must persist goes through a Rust command to a visible file.
4. **On Windows, WebView2's data folder is inside the cache**: `<cache>/WebView`, by default `Seura Photos/Seura Photos Cache/WebView` in the home folder (decisions 0015 and 0019). It's visible, moves with the cache, and is covered by the cache's "safe to delete" promise.
5. **CI enforces it.** `scripts/app_data_audit.py` runs the built app on both platforms (the real `.app` bundle on macOS, so the system sees the true identifier), quits it, and fails if any file named for the app (product name, binary, or identifier) appeared outside `~/Seura Photos` (decision 0015; it also fails on anything written to M1's `Documents/Seura Photos`). The same script can be run by hand on a real machine.

## What is still written, as measured

Measured 2026-10-18 on Tauri 2.12.1 with a 15-second run of the app: on Nevada's Windows 11 PC, on his MacBook Pro (macOS 26.6.2, Apple Silicon, the bundled `.app`), and in CI on `windows-latest` and `macos-latest`:

| Where | Windows | macOS |
| --- | --- | --- |
| `Documents/Seura Photos/Cache/WebView` (M1's location, before decisions 0015 and 0019) | 132 files, about 2 to 6 MB (WebView2's own browser data, empty of website data because of InPrivate) | Not used |
| Hidden app-data folders (`%LOCALAPPDATA%`, `%APPDATA%`, `AppData\LocalLow`; `~/Library`) | Nothing | Nothing named for the app, on the MacBook Pro and in CI |

Things that are outside this decision because they aren't data:

- **The installed program.** Tauri's per-user NSIS installer puts the program itself in `%LOCALAPPDATA%\Seura Photos`. That's where per-user Windows programs live; it's removed by uninstalling. On macOS the app lives wherever the user put the `.app`.
- **GPU shader caches** the graphics system keeps for every program that uses the GPU, which Seura does for export and edited thumbnails (decision 0004). On Windows, Direct3D's `%LOCALAPPDATA%\D3DSCache\<hash>` (a folder per program, about 0.5 MB, found in the M5 audit, #231) and the graphics driver's own shared cache, such as `%LOCALAPPDATA%\NVIDIA\DXCache`; on macOS, Metal's cache in the per-user cache folder, named after the app's identifier. Seura doesn't write them and there's no supported way to move or turn them off, short of compiling every shader at each launch. They're small and rebuilt if deleted. The Windows uninstaller removes Seura's `D3DSCache` folder if it can identify it: the folder's name is a hash, but its files record the program's full path. Microsoft doesn't document that format, so a folder that can't be read, or that names any other program, is left alone; the driver's shared caches can't be picked apart.
- **The update installer,** downloaded to the system's temporary folder (SET-4) and deleted after installing; one left by an interrupted update is deleted at the next launch, or by the uninstaller.
- **System-wide records** the operating system keeps about every app, in its own files rather than ones named for Seura: Spotlight's index, the macOS "reopen at login" list, Windows' recent-programs lists. Seura can't control or remove these.

## Watch list

Not seen in the measurements, but known to appear for some apps, and caught by the CI audit if they ever do:

- **macOS:** `~/Library/Saved Application State/app.seuraphotos.desktop.savedState` (window restoration when "Close windows when quitting an application" is off), `~/Library/Preferences/app.seuraphotos.desktop.plist` (`NSUserDefaults`), and `~/Library/Caches`, `~/Library/HTTPStorages`, or `~/Library/WebKit` folders named for the identifier (likely once the updater makes network requests, SET-4).
- **Windows:** `%LOCALAPPDATA%\app.seuraphotos.desktop`, if WebView2 or a Tauri plugin ever falls back to its default folder.

If one appears, minimize it if the platform allows, then add it to the table above with what removes it.

## Removal

- **Windows:** the uninstaller (CLN-5) removes, without asking, the WebView folder, Seura's `D3DSCache` folder, a leftover update installer, and the installer's registry entries. If `%APPDATA%\app.seuraphotos.desktop` or `%LOCALAPPDATA%\app.seuraphotos.desktop` exists, it goes to the Recycle Bin: Seura never writes there, so whatever is in it is unexpected, and moving it can't lose anything.
  Changed 2026-12-24: Tauri's "Delete the application data" checkbox, which covers only those two folders, was to stay as a safety net. It's removed, since beside Seura's own choices it would seem to mean the settings and edits. In Tauri's template the same checkbox also decides whether the installer's registry entries (install location and language) are removed, so that has to be kept without it.
- **macOS:** there is no uninstaller; users drag the app to the Trash. If anything from the watch list ever appears, the full reset in Cleanup (CLN-2) removes it too.

## Alternatives considered

- **Accept the defaults and document them.** Simplest, but 79 MB of hidden data after a single launch is exactly what "nothing hidden" exists to prevent.
- **Put WebView2's data in `Documents/Seura Photos` outside the cache.** Visible, but then it isn't covered by the cache's "safe to delete, rebuilt automatically" promise, and it wouldn't move when the user moves the cache off a synced Documents folder (SET-1).
- **Rely on incognito alone on Windows.** InPrivate still needs a data folder, so the default `%LOCALAPPDATA%` location would remain.

## Consequences

- No browser storage in the UI. UI state that must survive a restart (such as the thumbnail size, BRW-3) is stored through Rust in the settings file.
- When settings let the user move the cache (M2), the WebView folder moves with it. WebView2 doesn't support data folders on network drives, so if the chosen cache location is on one, the WebView folder needs a local fallback inside `Documents/Seura Photos`. To be handled with SET-3.
- Clearing the cache while the app is running can't remove the WebView folder, because WebView2 holds its files open. Clearing it at the next launch, before the web view starts, is part of CLN-2.
- The CI audit also runs every time a dependency or Tauri version changes, so a new hidden write is caught in the pull request that introduces it.
