# Development

This document is for contributors. To use the app, download it from [Releases](https://github.com/riseshia/pianosh/releases).

For the architecture and the crates, see [Design](design.md).

## Set up

[mise](https://mise.jdx.dev) installs the tools in the versions that CI uses, which are in `mise.toml`. The app also needs the [prerequisites of Tauri](https://v2.tauri.app/start/prerequisites/) for your system.

```sh
mise trust
mise install
```

## Run the checks

```sh
mise run check
```

This checks the formatting, runs Clippy and the tests of `core` and `listen`, lints the workflows with [arbitre](https://arbitre.jdx.dev), which used to be called jactionlint, builds the homepage into `target/site`, and collects the licenses of the Rust libraries. `mise tasks` lists the single checks. The tests need neither models nor audio files.

`mise run app` lints, tests and builds the app. CI does this on Windows and macOS for each pull request.

## Judge real songs

The tests use made-up songs. Before and after a change to the conversion or the arranging, also run:

```sh
mise run songs
```

This converts every `data/judge/songs/*.lead.json` of the main checkout and prints only what became worse (`-`) or better (`+`) than in the baseline, with the bar and the time. It needs no models and works on half of the cores, unless `mise run songs -j 4` says how many. How a hand holds the grips is kept in `target/grips.json` until `core/src/pose.rs` changes. The `data` folder is not in the repository, because it has data from real recordings. The [judge](design.md#judging-a-score) decides what a fault is.

| Exit code | Meaning |
|---|---|
| 0 | Nothing is worse |
| 1 | Something is worse |
| 2 | An analysis was made by other code or models than those in `listen` now, so nothing was judged |
| 3 | A file is missing or cannot be read |

If a change is intended, read the list and then make it the baseline, with the reason:

```sh
mise run songs --accept "Why this is better"
```

The reason and the list are put at the top of `baseline.md` beside the songs. `baseline.jsonl` has one line for each fault, so two versions of it can be compared. Known faults stay in the baseline and do not hide new ones.

After a change to `listen`, hear the songs again with `cargo run --release -p scoregen-listen --example hear`, whose `lead` output says what it was made by. To judge only what follows the hearing, use `mise run songs --old`.

## Build the app

```sh
cargo build --release -p pianosh
```

To analyse audio, the app also needs the ONNX Runtime library (on Windows also `DirectML.dll`, on macOS also `libonnxruntime_providers_webgpu.dylib`) in a `models` folder next to the executable, or in `Contents/Resources` of a macOS app. It is not in this repository. `release/package.sh` shows where it comes from. The app downloads the weights of the models itself, see [Design](design.md#models).

The app has been tried on Windows 11 and on a Mac with an M1 and macOS 26. The paths for Linux are untested.

## Release

1. Set the new version in `Cargo.toml` and `app/tauri.conf.json`, run `cargo check` to update `Cargo.lock`, and commit. The version is three numbers, such as `0.2.0`. A test version has `-alpha`, `-beta` or `-rc` after them, with or without a number, such as `0.2.0-beta.1`. The workflow stops at any other.
2. When CI has passed on that commit, push a tag with the same version. Otherwise no release is drafted:

   ```sh
   git tag v0.2.0
   git push origin v0.2.0
   ```

3. The Release workflow builds the apps and drafts a release with the files and their checksums, as a pre-release if it is a test version. Try the files, write the notes and publish the draft, as the latest release if it is not a test version. Within a day, the app then tells its users of the new version when it starts. It says nothing of drafts and pre-releases.

To get the files without a release, start the Release workflow by hand. They are attached to the run as artifacts.

The Windows app is a folder in a zip file and has no installer. It stores its data in `%APPDATA%\dev.pianosh.app`, and WebView2 stores its own in `%LOCALAPPDATA%\dev.pianosh.app`.

The apps are not signed with a paid certificate. The macOS app has an ad-hoc signature, without which it would not start on Apple silicon.
