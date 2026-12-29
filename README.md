# pianosh

Turns a recording of a song into piano sheet music, and arranges it for the player: easier, or with another left hand.

- `core`: from heard notes to a score, and the arranging. Rules only.
- `listen`: hears notes, beats, chords and melody in a recording.
- `app`: the desktop app (Tauri).

![An arrangement compared with the original](docs/images/compare.png)

How to use it: [English](docs/usage.md), [日本語](docs/usage.ja.md) · [Design](docs/design.md)

What the app is made with and under which licences: [app/LICENSES.md](app/LICENSES.md).
Recordings and models are not part of this repository.

```sh
cargo test --release -p scoregen-core -p scoregen-listen
```
