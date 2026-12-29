# pianosh

A desktop app that turns audio recordings into piano sheet music and arranges it to suit the player.

- Transcribes piano recordings, and arranges songs and band music for piano
- Offers arrangements at several difficulty levels, for the whole song or a single section
- Takes the player's hand span into account
- Exports PDF and MusicXML
- Processes audio locally

![Comparing an arrangement with the original](docs/images/compare.png)

## Documentation

- User guide: [English](docs/usage.md), [日本語](docs/usage.ja.md)
- [Design](docs/design.md)

## Status

There is no release yet. The app is developed and tested on Windows. macOS builds have not been tested.

## Development

The project is a Cargo workspace.

| Crate | Purpose |
|---|---|
| `core` | Score generation, arrangement, difficulty, MusicXML |
| `listen` | Audio analysis with neural networks (ONNX Runtime) |
| `app` | Desktop app (Tauri) |

Run the tests, which need neither models nor audio files:

```sh
cargo test -p scoregen-core -p scoregen-listen
```

Build the app:

```sh
cargo build --release -p scoregen
```

To analyse audio, the app also needs the ONNX Runtime library and the converted models in a `models` folder next to the executable. They are not in this repository.

## License

The source code is licensed under the [MIT License](LICENSE). Bundled components and models have their own licenses, listed in [app/LICENSES.md](app/LICENSES.md). The model used for songs and band music (CC BY-NC 4.0) does not permit commercial use.
