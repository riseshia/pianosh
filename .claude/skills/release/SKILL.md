---
name: release
description: Publish a new version of pianosh. Use when the user has asked for a release, for example "0.1.3 릴리스하죠" or "release it".
---

Release only on the user's word. Before it, the rules have had their tidying round (skill `tidy-rules`).

1. On a branch `release-X`: version in `Cargo.toml` and `app/tauri.conf.json`, `cargo check`, commit. Pictures and guide agree with the app. `mise run check` passes, and the baseline of `mise run songs` is accepted with reasons.
2. Look for titles of songs, names, local paths and personal data in `git diff main...release-X` and in the commit messages.
3. Songs that are stored open as before: open copies, never the library itself.
4. Push the branch, `git tag -a vX -m "pianosh X"` on its last commit, and push the tag. The Release workflow takes about ten minutes and drafts the release.
5. Download the draft, check the checksums, unpack both zip files and look at the version.
6. Write plain release notes: what is new for someone who uses the app, in English and Japanese, and how to update. Leave out what was or wasn't tested. Publish: `gh release edit vX --notes-file <file> --draft=false --prerelease=false --latest`.
7. Only then bring `main` forward to the branch and push it, as this also publishes the homepage, whose links need the release.
