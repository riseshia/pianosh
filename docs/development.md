# Development

This document is for contributors. To use the app, download it from [Releases](https://github.com/riseshia/pianosh/releases).

For the architecture and the crates, see [Design](design.md).

## Run the tests

The tests need neither models nor audio files.

```sh
cargo test -p scoregen-core -p scoregen-listen
```

## Build the app

```sh
cargo build --release -p scoregen
```

To analyse audio, the app also needs the ONNX Runtime library and the converted models in a `models` folder next to the executable. They are not in this repository.

Only Windows is supported. The code has paths for macOS and Linux that have not been tested.
