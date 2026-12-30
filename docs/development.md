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

This checks the formatting, runs Clippy and the tests of `core` and `listen`, lints the workflows with [arbitre](https://arbitre.jdx.dev), which used to be called jactionlint, and builds the homepage into `target/site`. `mise tasks` lists the single checks. The tests need neither models nor audio files.

`mise run app` lints, tests and builds the app. CI does this on Windows and macOS for each pull request.

## Build the app

```sh
cargo build --release -p pianosh
```

To analyse audio, the app also needs the ONNX Runtime library (on Windows also `DirectML.dll`, on macOS also `libonnxruntime_providers_webgpu.dylib`) in a `models` folder next to the executable, or in `Contents/Resources` of a macOS app. It is not in this repository. `release/package.sh` shows where it comes from. The app downloads the weights of the models itself, see [Design](design.md#models).

Only Windows has been tested. The app compiles for macOS but has not been seen to run there, and the paths for Linux are untested.

## Release

1. Set the new version in `Cargo.toml` and `app/tauri.conf.json`, run `cargo check` to update `Cargo.lock`, and commit.
2. Push a tag with the same version:

   ```sh
   git tag v0.2.0
   git push origin v0.2.0
   ```

3. The Release workflow builds the apps and drafts a release with the files and their checksums. Try the files, edit the notes and publish the draft.

To get the files without a release, start the Release workflow by hand. They are attached to the run as artifacts.

The Windows app is a folder in a zip file and has no installer. It stores its data in `%APPDATA%\dev.pianosh.app`, and WebView2 stores its own in `%LOCALAPPDATA%\dev.pianosh.app`.

The apps are not signed with a paid certificate. The macOS app has an ad-hoc signature, without which it would not start on Apple silicon.
