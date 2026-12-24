# A Viewer test that depended on timing

2026-12-23

The Windows checks failed on #320, which changes no Rust code, in a test from LIB-9: a request waiting for a photo gives up when the Viewer moves on. The test gave the waiting thread 100 ms to start, and CI's computer took longer, so nothing was waiting yet when the Viewer "moved on".

Claude Code made the thread start late on purpose and got the same failure, then changed the test to watch for the waiting itself instead of allowing time for it. The app was right all along; only the test changed.
