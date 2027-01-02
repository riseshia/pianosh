---
name: release
description: Publish a new version of pianosh. Use when the user has asked for a release, for example "0.1.3 릴리스하죠" or "release it".
---

Release only on the user's word. Before it, the rules have had their tidying round (skill `tidy-rules`).

The code gets its upkeep between releases, not when a release is asked for, or nobody could say when it will be out. A round of an area is due when enough has changed since its last one, and comes before the next new feature. At the release only look whether one is due: a small one is done, a large one is named to the user, who decides whether the release waits. The notes stay the same. Measure, compare with the last round, and repair what got worse or what is worth it:

- Speed and memory of the analysis: seconds and peak memory of each step, on a graphics card and on the processor, for a band song and a piano recording, with nothing else running.
- CI: minutes of a push and of a release, and what is built although it hasn't changed.
- Tests: faults that no test would notice, first those that lose a user's work or a sung note. Tests that say the same thing twice or break without a change of behaviour go.
- Code of `app`, `listen` and `core`: what is no longer used, and files that do several things.

1. On a branch `release-X`: version in `Cargo.toml` and `app/tauri.conf.json`, `cargo check`, commit. Pictures and guide agree with the app. `mise run check` passes, and the baseline of `mise run songs` is accepted with reasons.
2. Look for titles of songs, names, local paths and personal data in `git diff main...release-X` and in the commit messages.
3. Songs that are stored open as before: open copies, never the library itself.
4. Push the branch and wait until its CI is green (a draft pull request runs it), as no release is drafted without. `git tag -a vX -m "pianosh X"` on its last commit, and push the tag. The Release workflow takes about ten minutes and drafts the release.
5. Download the draft, check the checksums, unpack both zip files and look at the version.
6. Write plain release notes: what is new for someone who uses the app, in English and Japanese, and how to update. Leave out what was or wasn't tested. Publish: `gh release edit vX --notes-file <file> --draft=false --prerelease=false --latest`.
7. Only then bring `main` forward to the branch and push it, as this also publishes the homepage, whose links need the release.
