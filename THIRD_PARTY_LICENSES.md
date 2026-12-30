# Third-party licenses

The links in the License column lead to the full texts.

## In this repository

| Component | Purpose | License |
|---|---|---|
| [Verovio 6.5.0](https://github.com/rism-digital/verovio/tree/version-6.5.0) (`app/ui/verovio-toolkit-wasm.js`, unchanged), © the Verovio authors and RISM Digital Center | Draws the scores | [LGPL 3.0](licenses/LGPL-3.0.txt), which adds to the [GPL 3.0](licenses/GPL-3.0.txt) |
| [Leipzig](https://github.com/rism-digital/leipzig) (`app/assets/Leipzig.ttf`) | Font of the notes | [SIL OFL 1.1](licenses/Leipzig-OFL.txt) |
| [Upright Piano KW](https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html), FreePats project | Sound of the piano | CC0 1.0 |
| [POP909](https://github.com/music-x-lab/POP909-Dataset), © 2020 Music X Lab (`core/assets/patterns.json`) | Figures of the left hand | [MIT](licenses/POP909.txt) |
| [Transkun](https://github.com/Yujia-Yan/Transkun), © 2021 Yujia Yan (graphs `listen/graphs/piano*.onnx`) | Hears the notes of a piano | [MIT](licenses/Transkun.txt) |
| [Beat This!](https://github.com/CPJKU/beat_this) (graph `listen/graphs/beats.onnx`) | Hears the beats of a piano | [MIT](licenses/BeatThis.txt) |
| [HTDemucs](https://github.com/facebookresearch/demucs) (graph `listen/graphs/instruments.onnx`) | Tells the instruments apart | [MIT](licenses/Demucs.txt) |

## Only in the released app

| Component | Purpose | License |
|---|---|---|
| [ONNX Runtime](https://github.com/microsoft/onnxruntime), with its WebGPU plugin on macOS | Runs the networks | [MIT](licenses/ONNXRuntime.txt) |
| [DirectML](https://www.nuget.org/packages/Microsoft.AI.DirectML) | Runs them on graphics cards in Windows | [Microsoft](https://www.nuget.org/packages/Microsoft.AI.DirectML/1.15.4/License), may be passed on with apps |
| [Microsoft Visual C++ runtime](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files) | Needed by ONNX Runtime in Windows | Microsoft, may be passed on with apps |
| [Tauri](https://tauri.app) and other Rust libraries | The app itself | MIT or Apache 2.0, Symphonia MPL 2.0 |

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

The last two hear melody, chords and sections of songs. Their graphs (`listen/graphs/song_*.onnx`) contain none of their
weights.
