# Third-party licenses

The links in the License column lead to the full texts.

## In this repository

| Component | Purpose | License |
|---|---|---|
| [Verovio 6.5.0](https://github.com/rism-digital/verovio/tree/version-6.5.0) (`app/ui/verovio-toolkit-wasm.js`, unchanged), © the Verovio authors and RISM Digital Center | Draws the scores | [LGPL 3.0](licenses/LGPL-3.0.txt), which adds to the [GPL 3.0](licenses/GPL-3.0.txt). [What it contains](licenses/Verovio-ThirdParty.txt): MIT, BSD, SIL OFL 1.1 |
| [Leipzig](https://github.com/rism-digital/leipzig) (`app/assets/Leipzig.ttf`) | Font of the notes | [SIL OFL 1.1](licenses/Leipzig-OFL.txt) |
| [Upright Piano KW](https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html), FreePats project | Sound of the piano | CC0 1.0 |
| [POP909](https://github.com/music-x-lab/POP909-Dataset), © 2020 Music X Lab (`core/assets/patterns.json`) | Figures of the left hand | [MIT](licenses/POP909.txt) |
| [Transkun](https://github.com/Yujia-Yan/Transkun), © 2021 Yujia Yan (graphs `listen/graphs/piano*.onnx`) | Hears the notes of a piano | [MIT](licenses/Transkun.txt) |
| [Beat This!](https://github.com/CPJKU/beat_this) (graph `listen/graphs/beats.onnx`) | Hears the beats of a piano | [MIT](licenses/BeatThis.txt) |
| [SheetSage2-Refined](https://github.com/anime-song/SheetSage2-Refined), © 2026 anime-song (graph `listen/graphs/bars.onnx`; the search in `core/src/bars.rs` follows its `bar_tracker.py`) | Finds the bars of a piano recording | [MIT](licenses/SheetSage2-Refined.txt) |
| [HTDemucs](https://github.com/facebookresearch/demucs) (graph `listen/graphs/instruments.onnx`) | Tells the instruments apart | [MIT](licenses/Demucs.txt) |

## Only in the released app

| Component | Purpose | License |
|---|---|---|
| [ONNX Runtime](https://github.com/microsoft/onnxruntime), with its WebGPU plugin on macOS | Runs the networks | [MIT](licenses/ONNXRuntime.txt) |
| [DirectML](https://www.nuget.org/packages/Microsoft.AI.DirectML) | Runs them on graphics cards in Windows | [Microsoft](https://www.nuget.org/packages/Microsoft.AI.DirectML/1.15.4/License), may be passed on with apps |
| [Microsoft Visual C++ runtime](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files) | Needed by ONNX Runtime in Windows | Microsoft, may be passed on with apps |
| [WebView2 loader](https://www.nuget.org/packages/Microsoft.Web.WebView2), part of `pianosh.exe` | Opens the window in Windows | [BSD 3-Clause](licenses/WebView2.txt) |
| [Tauri](https://tauri.app), about 260 other Rust libraries and the Rust standard library | The app itself | MIT, Apache 2.0, BSD, ISC, Zlib, Unicode 3.0, CC0 1.0, CDLA Permissive 2.0 and MPL 2.0 |

The file `licenses/Rust-libraries.txt` in the app names all Rust libraries with their license texts. On macOS, the `licenses`
folder is in `pianosh.app/Contents/Resources`.

These Rust libraries are under the [Mozilla Public License 2.0](https://www.mozilla.org/en-US/MPL/2.0/). They are used
unchanged, and their source code can be had there:

| Library | Purpose | Source code |
|---|---|---|
| `symphonia`, `symphonia-bundle-flac`, `symphonia-bundle-mp3`, `symphonia-codec-aac`, `symphonia-codec-pcm`, `symphonia-codec-vorbis`, `symphonia-common`, `symphonia-core`, `symphonia-format-isomp4`, `symphonia-format-ogg`, `symphonia-format-riff`, `symphonia-metadata` | Read audio files | [GitHub](https://github.com/pdeljanov/Symphonia), [crates.io](https://crates.io/crates/symphonia) |
| `option-ext` | Helps to find the folder of the app's data | [crates.io](https://crates.io/crates/option-ext) |

## Downloaded at run time

What the networks have learned is not part of this app. It downloads the files from their authors once the user agrees,
before the first analysis.

| Files | Size | License |
|---|---|---|
| [Transkun](https://github.com/Yujia-Yan/Transkun) 2.0 | 56 MB | [MIT](licenses/Transkun.txt) |
| [Beat This!](https://github.com/CPJKU/beat_this) `final0` | 81 MB | [MIT](licenses/BeatThis.txt) |
| [HTDemucs](https://github.com/facebookresearch/demucs) | 84 MB | [MIT](licenses/Demucs.txt) |
| [SheetSage2](https://huggingface.co/m-a-p/SheetSage2) by m-a-p | 229 MB | [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/), not for commercial use |
| [MERT-v2-FullSong](https://huggingface.co/m-a-p/MERT-v2-FullSong) by m-a-p | 2.5 GB | [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/), not for commercial use |
| [SheetSage2-Refined](https://huggingface.co/anime-song/SheetSage2-Refined) by anime-song, `beat-v7u` | 8 MB | [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/), not for commercial use |

SheetSage2 and MERT-v2-FullSong hear melody, chords and sections of songs, and with SheetSage2-Refined the bars of piano
recordings. Their graphs (`listen/graphs/song_*.onnx` and `listen/graphs/bars*.onnx`) contain none of their weights.
