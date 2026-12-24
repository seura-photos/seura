# Cloud services: Google Drive and Dropbox on both computers

2026-12-24, slice 7 of M7 (#277, #162). Nevada set up both services on the Mac. Each computer added generated photos to the test folders, for the other to see as in the cloud.

- **Seura 0.5 downloads every photo in a Google Drive folder on Windows.** This was suspected in November and is now measured, by watching Drive's own cache. Reading 12 bytes of a photo downloads all of it, and so does asking Windows for its thumbnail. OneDrive and Dropbox give Windows a thumbnail without a download; Drive doesn't.
- **Now it downloads none.** Seura recognizes Drive's volume and treats its photos as in the cloud. It asks Windows only for thumbnails it already keeps. Most photos there show "In the cloud" instead of a picture until they're opened. That is the cost of LIB-9's rule on this one service.
- **A photo that has been opened counts as on the computer until Seura closes,** Claude Code's choice. Otherwise its cloud badge would never go, and zooming to 100% would be refused straight after the download.
- **Delete still works on Drive.** The rule for cloud-only photos would have stopped it, but Nevada found in November that such photos reach the Recycle Bin. Claude Code deleted one that was only in the cloud, and it was whole in the Recycle Bin.
- **Seura didn't know Drive was a cloud service on Windows,** so the delete confirmation didn't say the photo leaves Drive too, and the one-time message about edit files never came. Both now do.
- **A thumbnail from the cloud service was never replaced.** The Mac session found that Drive's are 128-pixel squares with the sides cut off. Following that up, Claude Code found that Seura stored the service's image as if it were its own, so it stayed after the download, for every service. It's now kept apart, and Seura's own takes over. Thumbnails already stored by 0.5 stay as they are until the cache is cleared.
- **Dropbox on Windows needed nothing:** scanning, badges and thumbnails downloaded none of 29 cloud-only photos, and Delete leaves them and says why.
- **On the Mac, scanning and thumbnails download nothing** in either service. macOS asked for permission before a program could list each service's folder, and the listing hung without an error until it was answered. Seura still has to be tried there.
- **A mistake, caught before it went into the design:** Claude Code told Nevada that Drive's settings don't hold its drive letter. They do, inside an undocumented binary value. Asking the volume is still the better way.
