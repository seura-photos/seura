# 2026-12-23: Security updates, and a crafted edit file that crashed Seura (#268)

- **Back after about two weeks away,** with everything #268 was waiting for now allowed by the two-week rule (decision 0012): `url` 2.5.9, `cookie` 0.18.3 and `pin-project-lite` 0.2.19. Their ignores are gone from `deny.toml`.
- **Two more had come up meanwhile:**
  - `serde_json` 1.0.154 had three new advisories (RUSTSEC-2026-0649, 0650 and 0659), fixed in 1.0.157 (2026-12-07).
  - `serde` 1.0.229 was yanked on 2026-12-08, replaced by 1.0.230 the same day.
- **One of the advisories was a real bug in Seura, not just a warning.** RUSTSEC-2026-0650: a file made to nest far past the parser's limit overflows the stack, which ends the app at once. It needs a `serde_json` feature Seura doesn't ask for, but Tauri turns it on, so the app has it. Claude Code wrote such an edit file as a test: with 1.0.154 the test process crashed, and with 1.0.157 it's an ordinary "can't read this file" error (FIL-4). Someone would have to make the file on purpose and get it into a library folder, so it's unlikely, but Seura reads every edit file in a folder it scans, so it would have crashed there each time. 0.5.0 and earlier have it.
- **The test stays,** in `crates/seura-edit/tests/format.rs`. It only means something when the whole workspace is tested together, as CI does, since that's what turns the feature on.
