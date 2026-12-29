# pianosh

Turns a recording of a song into piano sheet music, and arranges it for the player: easier, or with another left hand.

- `rust/core`: from heard notes to a score, and the arranging. Rules only.
- `rust/listen`: hears notes, beats, chords and melody in a recording.
- `rust/app`: the desktop app (Tauri).

What the app is made with and under which licences: [rust/app/LICENSES.md](rust/app/LICENSES.md).
Recordings and models are not part of this repository.

```sh
cd rust
cargo test --release -p scoregen-core -p scoregen-listen
```
