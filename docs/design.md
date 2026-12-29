# Design

What is where, and why it is that way. How each part works is in the code.

```mermaid
flowchart LR
  R[Recording] --> K{Kind}
  K -- piano --> P[Notes and beats]
  K -- song --> L[Melody, chords, beats, sections]
  P -- quantize --> S[Score for two hands]
  L -- compose --> S
  S --> A[Arrangements]
  A --> M[MusicXML] --> V[Screen, PDF]
```

| Folder | Task | Knows nothing of |
|---|---|---|
| `listen` | Runs the neural networks on a recording | Arranging, files of the app |
| `core` | Turns what was heard into a score, and arranges it | Sound files, networks, the screen |
| `app` | Library of songs, commands, and the screen in `app/ui` | Music |

## Hearing

- **Piano recordings** are written down as played: Transkun hears the notes, Beat This! the beats.
- **Other music** is not written down note by note. That gives a heap of notes that no two hands can play. Instead, SheetSage2 hears melody, chords, beats and sections, and `compose` writes an accompaniment to them. HTDemucs separates the bass for its rhythm.
- What was heard is kept beside the song. Hearing takes minutes and arranging does not, so *Arrange again* starts from there.
- The networks run on the graphics card if they can, and else on the processor.
- The weights of SheetSage2 may not be used commercially. They are not part of the app or of this repository. Each user agrees to that and downloads them from the authors.

## Arranging

Rules only, without a language model: it works offline, gives the same result each time, and can be tested.

- **Sung notes are never left out.** They are what the song is known by.
- **Whole figures change, not single places.** One missing note in a repeated figure sounds like a mistake.
- **The same melody gets the same change**, wherever it returns.
- **All versions are offered.** Which one is good is for the player to say. Ranking them by a model was tried and dropped.

### Difficulty

Counting notes does not work. Three notes under a resting hand are no harder than two, but an octave is hard for a small hand, and so is a leap without time.

`hand` therefore looks for the easiest fingering of each hand and adds up what is left: how far the hand has to open, how far it travels in how much time, and fingers used again too soon. The difficulty of a song comes from its hardest tenth, because that decides whether somebody can play it.

- The hand is given by its span in centimetres. A span of 20 cm just reaches an octave, so 11 semitones are taken as comfortable. The rest follows from the width of the keys.
- Only the spans between fingers come from measurements. **The other numbers are estimates** that have not been compared with players yet.
- How well both hands go together is not taken into account.

*A little easier* (`ease`) uses this to find hard places, and changes the figures they belong to.

## Screen

- Rust sends MusicXML, and Verovio draws it in the web view. The PDF is made from the same drawings, so it looks like the screen.
- Rust sends no sentences, only keys such as `error.save` with a detail. The words are in `app/ui/locales`. The test `core/tests/texts.rs` fails when a text is missing, unused or written into the code.

## Tests

`core/tests/golden` has made-up songs with what the first version of the program, in Python, made of them. They contain no real music. Difficulty and the stages that came later have tests of their own.
