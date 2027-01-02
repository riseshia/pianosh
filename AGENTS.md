# pianosh

A desktop app (Rust, Tauri) that turns a recording into piano sheet music and arranges it. The product is the score that a person plays, not its playback.

- What the parts are and why they work as they do: [docs/design.md](docs/design.md). Read the section about what you change first.
- Setup, checks, judging real songs, release: [docs/development.md](docs/development.md).

| Folder | What |
|---|---|
| `core` | From what was heard to written hands: arranging, difficulty, score. No I/O, no models |
| `listen` | Runs the models on a recording |
| `app` | The Tauri app, its pages and texts |
| `site`, `tools/site` | The homepage |
| `release` | Scripts for releases |

## Checks

- `mise run check` before every commit. It needs no Windows or macOS.
- `mise run songs` before and after every change to converting or arranging. Explain each line that became worse.
- CI lints, tests and builds the app on Windows and macOS.

## What a score has to be

1. First of all the song itself as a piano version. Easier versions and other styles are made from it.
2. Notes that are sung are never lost.
3. An accompaniment is regular, also where it is complex. It changes for a reason.
4. The same phrase is arranged the same way each time.
5. A person can play it. That no grip is out of reach doesn't show that: count leaps and how often they come.
6. Difficulty is an axis of its own, not a fault. It is lowered in the easier versions.

## Changing the rules of arranging

- The app arranges by rules. It calls no language model and contains no Python.
- A rule must be general and short. A rule that acts in one or two songs isn't worth its lines.
- Design an experiment before measuring, limits included: [docs/experiments.md](docs/experiments.md). Say how many settings were tried.
- Confirm a rule on songs it was not made with.
- Performances by people have slips, and the hearing adds its own. Trust only what several of them share, and never copy one.
- Work in this order: add or remove, then tidy, then release.

## Code

- Full paths instead of `use`. Clippy has no warnings.
- Comments say why, not what.
- Texts of the app are in `app/ui/locales`, in English, Japanese and Korean. Change all three.

## This repository is public

Never commit recordings, scores or analyses of real songs, their titles, names of performers or users, local paths or personal data. They belong in `data/`, which is ignored. Models are downloaded from the addresses of their authors.
