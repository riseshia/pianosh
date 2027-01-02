# Design

This document describes the architecture of the app and the reasons behind its main design decisions. It is intended for contributors.

## Overview

```mermaid
flowchart LR
  A[Audio] --> B{Type}
  B -- Piano recording --> C[Transcription]
  B -- Other music --> D[Melody, chords, beats, sections]
  C --> E[Two-hand score]
  D --> E
  E --> F[Arrangements]
  F --> G[MusicXML]
  G --> H[Screen and PDF]
```

| Crate | Responsibility | Depends on |
|---|---|---|
| `core` | Score generation, arrangement, difficulty, MusicXML | – |
| `listen` | Audio decoding and model inference | `core` |
| `app` | Song library, Tauri commands, user interface | `core`, `listen` |

`core` performs no I/O, so its tests need neither audio nor models.

## Audio analysis

| Task | Model | Used for |
|---|---|---|
| Detect the type of music, take the band apart | HTDemucs | All music |
| Transcribe notes | Transkun | Piano recordings, and the instruments of a band |
| Pitch of the bass, strokes of kick and snare | None (signal processing) | Other music |
| Detect beats and bars | SheetSage2-Refined on MERT-v2, or Beat This! where that is not sure | Piano recordings |
| Extract melody, chords, beats and sections | SheetSage2 with MERT-v2 | Other music |

**Songs are reduced to what two hands can play.** A note-by-note transcription of a band contains far more. The app keeps the melody and chooses from the rest what matters most (`core/src/compose.rs`). What it keeps follows the recording as closely as a very good amateur can play it. The easier arrangements are made of this.

**The Original is composed anew.** Hands that follow a band stroke by stroke have many notes but no aim. So the two hands of the Original are written from the tune, the chords and the rhythm of the band, in this order: the right hand over the left hand that follows the band (`core/src/right.rs`), a left hand under it (`core/src/plan.rs`), and the right hand once more over that. Songs without chords, sections or a band that was heard keep the hands that follow the recording. The next paragraphs say how those are made, and [Composing the Original](#composing-the-original) says how the new ones are.

The bars of a piano recording are heard by the bar head of SheetSage2-Refined, a small network on the same encoder as the song model. It weighs the layers of the encoder in its own way, so the app runs the same graphs with these weights in place of the others. For each moment the head says how likely a beat is, the first of a bar, a bar of so many beats, and so on. `core/src/bars.rs` then seeks the most likely way through the whole recording, in which the meter and the tempo may change. Two things are added to the work of its authors:

- The head sometimes counts a passage half or twice as fast as the rest, though the tempo stays. Such bars are joined or split, so that the score has one way of counting for one tempo.
- The result counts only if the head is sure: a bar has to be more likely by 0.75 at the bar lines than at the other beats, and at most a fifth of the bars may be counted in eighths or halves, which the score could not write. Pop played on the piano was at 0.8 or more in the 29 recordings tried. Most classical pieces are not, and there the bars of the head are no better than the others.

Otherwise, and for all that follows here, the beats are sought in what Beat This! hears (`core/src/beats.rs`). There, a bar of another length needs clear evidence, because music for one piano often seems to begin anew in the middle of a bar. Several bars in a row have to say so if all beats of the odd bar are heard. If one of them is only a guess, the bar was probably counted wrong, and its time is divided into full bars.

A player alone often takes the time freely: a beat lingers, and the next one is short again. So these beats are first sought as if every beat had its own length, only by what the beat tracker hears. If more than two fifths of them then differ in length from the one before, the recording is in free time, unless it is too short to tell. Its beats are sought in the same way again, and a beat without a stroke costs something. Otherwise it is in steady time. Then the tempo hardly changes, because that finds the beats better where the recording is unclear, and the strokes do not count, because a rhythm against the beat would draw the beats to itself. In performances of classical pieces in free time, this finds more of the beats and bar lines of the printed score. Where a stroke lies between two beats was found well enough before, so that part is the same for both.

The song model hears at most 300 seconds at once, and its answer has room for 5120 tokens. So a longer song is heard in windows, and each later one is told what is already written about its beginning. Where much is played, the room is used up before the window ends, also in a song that fits into one. The model then ends its answer as if the song were over. The app takes this from the length of the answer and goes on with another window (`join` in `listen/src/song.rs`).

The song model writes a melody note by note and always takes what is likeliest next. Where it goes on without a note although one sung note had a probability of a quarter or more and was likelier than any played one, the app writes it (`listen/src/tokens.rs`). This happens at calls and slides, and rarely: three notes in nine songs. Notes are not searched for in the isolated voice, because that finds mostly the ends of written notes and speech.

The model writes on sixteenths. A stroke of an instrument between two of them may get a note on both. If the recording has only one stroke there, the app keeps the note that is nearer to it, for as long as both. Sung notes stay as they are.

`core/src/heard.rs` compares what the parts of the band play, bar by bar:

- Strokes are placed on sixteenths, or on eighths if a beat is shorter than 0.45 seconds. A low string begins too slowly to show alone that it is between two eighths, so there a drum or another instrument has to agree.
- Bars that return with the same melody and chords are compared. All of them get the part of the bar that is most like the others, because that is one that somebody has played, and a vote on each note would not be. A bar keeps its own part if the drums change with it or if the bar beside it differs too.
- The quietest quarter of the notes around a bar is left out unless they come back, because most of them are mistakes.

The left hand (`core/src/left.rs`) plays what a pianist would play for the same bass and drums. A bass that repeats a note sounds full only because others play above it:

- It strikes the bass at each new chord, and in the middle of the bar if the drums do not answer there. What is left of the rhythm goes up and down through the chord above the bass. The snare becomes a chord, and after a chord comes a tone that was not in it, because hardly any pianist plays one of its own tones there.
- The rhythm is one that the bass has played in that section, the one most like all the others. A section that returns with the same bass gets the same rhythm.
- Notes of the bass that come back in most bars are kept, and so is a walk to the first note of the next bar.
- A version with fewer strokes of the same rhythm has the bass at each chord, the strong beats, and the one place off the beat that makes the rhythm what it is. **Easy** has to be clearly easier than this one. It was **A little easier** before, and [still is for some songs](#making-a-song-easier).
- **Easy** does not keep the rhythm of the song. Its left hand strikes at even distances: on each beat, or on every second one where a beat of the song is usually shorter than 0.45 seconds or the section is quiet. A hand that moves evenly is learnt sooner, also where it has more strokes than the rhythm of the song would leave. Who wants the rhythm has it in **A little easier**. A new chord is always struck, also between these places. Two strokes in a bar are the bass and a tone of the chord. The hand has one key at a time: where it answers the bass it takes the third, without which the chord is not clear. Another tone that the bass of the band has at that place stays. It does not ask whether the tune has the third already, because then it would change with the tune. Bars of three beats keep the rhythm of the song, without a stroke that only leads to the beat after it.

The right hand plays below the melody what the instruments play there, on the same beat and while a note is held. The held note is then written in a voice of its own, as long as it is held, and the chord struck with it belongs to the voice below.

Where too little is heard, some rules fill the gap:

- A bar with fewer than three strokes gets a broken chord that comes to rest, in eighths, or in quarters if a beat is shorter than 0.45 seconds, because eighths would make the quiet passages the busiest part of a fast song.
- A piano note dies away where a singer would hold it. If it takes 1.2 seconds or more until the next note of the tune, the right hand therefore goes on with single chord notes below it, mostly where the left hand rests. Shorter notes are left to ring. People seldom strike anything new below them, and in a fast song it sounds hurried.

A singer often comes in before the bar line and holds the note into the next chord. The chord tones struck with it end where a chord begins that does not have them, or they would sound against it. In the score, only the notes that are held on are tied.

In bars without a new note of the tune, the right hand plays the chords. If the last note is still held there, more than an octave above one of them, the hand cannot reach both, and the pedal does not keep the note over the next chord. The chords under it are then played within a sixth below it.

In loud passages, long notes of the tune are played in octaves, with fewer chord notes in between. Like some of the other rules, this comes from comparing the scores with piano arrangements by people, among them the 909 of POP909.

Where the melody rests for two beats or more, the band often plays something that belongs to the song. There, the app also listens to the original recording and adds the notes that taking it apart has removed. The right hand plays what is found.

Sometimes the whole band falls silent for a moment. The app finds these stops where the recording is suddenly at least 15 decibels quieter than the music around it. Both hands and the pedal rest there, and a low note marks where the band comes back. Without the silence, a listener does not recognise the passage even if the notes after it are right. The stops are kept with the song, so that arrangements made of a figure for a whole bar rest there as well, and after the end.

A silence from which the band does not come back is the end. Once a recording stays 20 decibels below its usual level, nothing new is played and the last chord rings on. If only a last chord follows the last note of the tune, the band does not come forward for it as it does between two lines.

Where the band strikes nothing for a bar or more, the piano strikes nothing either. The chord before it is held under the tune. Instruments that only go along with the tune do not count, but a new chord does, as its strokes may not have been heard. Nothing is struck after the last stroke of the recording, and a last chord that is broken slowly is written as one chord. In the songs that a person has arranged too, about one bar in thirty is changed by this, and the left hand is then mostly closer to the person's.

Some recordings end in free time: the band strikes its last chord, and one instrument runs on over it and gets slower. The beat tracker goes on counting there, so `core/src/free.rs` looks at the strokes instead. The last one of the band is the last of bass, kick, snare, a low note that rings or three notes that ring together. To ring is to last 0.15 seconds at any tempo, as what a transcription leaves behind is shorter. If notes come for a bar or more after it and nobody sings, the accompaniment holds its last chord until the end, in all versions. If these notes make one line that broadens, at least eight notes by steps and thirds, the line is written from its strokes in even values that end on a bar, and tempo marks play each note about as long as recorded. The song model is not asked there, as it places such notes on beats that do not exist. A line that goes on in time keeps the rhythm of the song model. None of this is done within a song, because no such place without a singer was found in nine songs. The judge, too, finds the beats of such an ending from the strokes of its notes, and keeps the guessed ones if a note was never struck.

The pedal is renewed in every bar and at every chord, on whichever beat it begins. The chords are kept with the song for this. Those of a piano recording are found in its notes.

The accompaniment follows the balance of the recording. The app measures how loud the singer and the band without its drums are in each bar, and plays the accompaniment as far below the tune, from 4 to 10 decibels. A passage that the band plays by itself keeps its strength.

**Analysis results are cached.** Inference takes minutes and arranging takes about a second. The results are stored with the song, so it can be converted again without repeating the inference. Songs that were analysed before the parts of the band were kept need only this part of it once. Until then they open with the score they have. The bars of a piano recording are kept apart from its notes in the same way.

**A conversion does not depend on the model for the bars.** It was added after the first release, and its author has terms of their own. Without the agreement to them, or if the download or the model fails, a piano recording gets the bars that Beat This! gives. The list of songs then offers the model.

Inference uses the GPU (DirectML on Windows, Metal through ONNX Runtime's WebGPU plugin on macOS, CUDA on Linux) and falls back to the CPU. On macOS the decoder of the song model always runs on the CPU, which is faster for its many small steps.

### Composing the Original

An accompaniment needs regularity, also where it is complex. So the left hand is planned before any of its upper tones is chosen, and changes only for a reason:

- Each tune has one idea of one or two bars for each loudness, which its sections repeat: the places that the band strikes most there, with a little of what it does in the whole song, and whether the hand goes up or down to each of them. The motion is that of the band.
- Places where the chord changes in a third of the bars belong to the idea and are low in every bar. No low place is alone for two beats.
- Sections side by side with another tune should not have the same rhythm. Of two that would, one gets one stroke more, one less or another one. If none of these fits, both stay as they are.
- Each chord begins with its bass, in the octave in which the low notes make a line of small steps. If the next stroke of the idea is only an eighth later, the bass waits for it. The line goes down to a close and up into a louder phrase, and louder sections lie lower.
- A phrase is eight bars, or what is left of a section. Its loudest inner bar has the fullest chords, where a later one counts a little more. Within a phrase, loudness changes only how many keys a stroke has, and not the rhythm.
- A phrase that is not loud breathes in its last bar if the tune rests there. Any other one leads to the next bass by a step in the scale of the song. Where that would be a half-tone outside the key signature of the bar and outside the chord, the key signature counts instead.
- No bar has fewer than two thirds of the keys of the bars around it that are as loud, unless it breathes. Its strokes get more keys, but there are no new ones. A hand that suddenly thins out sounds like a mistake.

Only then are the keys found, by a search for the cheapest way through the song. Tones should go the way of the idea and be as high as the band is there, between its own highest and lowest. A chord needs its third, which may be in the right hand. The hand should not travel far in little time. A leap of its middle over more than an octave costs the more the less time there is, up to a second, and one back again within half a second costs more. Instead, the low note of a chord may be taken an octave higher, and what follows lies over the octave that was taken. In loud bars it stays down on the strong beats if the hand can get there as fast as pianists do, and may then be followed by its fifth. Two upper tones below C3 are at least a fifth apart if the chord has such a pair in reach. A second low stroke in the first half of a bar that has nothing above it would sound empty: the same chord plays two of its upper tones there instead, and a new one gets a tone over its bass. Tones on the keys of the right hand are not offered, and those a semitone from them only if the chord has no others there.

The right hand plays tones of the chord under the tune, first where the original has some, as many as the loudness of the passage asks for. The last choruses get octaves. What the band plays between the lines of the tune becomes one line or one held chord. The last one or two notes before a line that an instrument takes over from the singer belong to that line and stay.

Where the hands that follow the band strike nothing for more than a bar, or have not begun, the composed ones do the same. The bar of the last chord is theirs as well.

A new song also says which notes are for the left hand (`Song::left`), and the score, the finger numbers and the practice view follow it. Without it, the hands are guessed from what is in reach, and two bars with the same keys may get different hands.

A new song keeps the hands that follow the band beside its notes (`Song::heard`), because **Easy** is made of them. Songs that an earlier version stored may not have them. They open with the Original that is stored, and their easier versions are made of it as before.

### Models

A network consists of a graph, which says what to calculate, and of weights, which are what it has learned. The graphs are in `listen/graphs` and are compiled into the app (1.7 MB). The weights are not distributed with the app. It downloads them once from the addresses of their authors, 3 GB in all, after the user has agreed (`app/src/weights.rs`). The weights of SheetSage2, MERT-v2 and SheetSage2-Refined are licensed under CC BY-NC 4.0.

**The weights are not converted.** ONNX Runtime can read weights from any file if the graph names the file, the offset and the length. The authors publish `.safetensors` files and PyTorch checkpoints. The latter are zip files, but PyTorch does not compress them. So the graphs refer to places in the original files. The app never unpickles a checkpoint, which could run code, and there is no conversion that could be interrupted. Because an offset is only right for one particular file, the app accepts a download only if its size and SHA-256 are the expected ones.

**A graph contains nothing learned.** Besides references, only numbers that belong to a formula are left in it, such as the square root of two. Where a network uses weights in another form than they are published in, for example turned or in full precision, the graph does that step. ONNX Runtime takes it once, when it loads the graph. The same goes for tables of positions.

The graphs were made outside this repository: the networks were exported from PyTorch (opset 17), with changes for what DirectML cannot do or does wrong. An operation may have at most 10 inputs and outputs together on Metal, so the graphs `song_encoder_0` to `song_encoder_5` split into ten in two steps. `song_decoder` takes what the encoder heard as one input for each layer. Cut up by the graph itself, 184 MB would be copied again for each token. A script then compared each value in the export with the published files, by its SHA-256. It replaced what it found with a reference and tables with their formula, and stopped at any other number. The results were compared with those of the export on real recordings.

If an author publishes a new file, its graph has to be made again, and `app/src/weights.rs` needs the new address, size and SHA-256.

## Arrangement

Arrangements are generated by rules, not by a language model. This makes them reproducible, testable and available offline.

The rules follow these constraints:

- Notes of the vocal melody are never removed.
- A repeated figure is changed in all its occurrences. Removing a note from only one of them sounds like a mistake.
- Sections with the same melody are changed together by default. They carry the same letter. The model also names the sections, such as verse and chorus, but the app does not show these names or rely on them to find the same melody, because some of them are wrong.

| Module | Output |
|---|---|
| `restyle`, `lighten` | The left-hand patterns, and their right hand |
| `in_place` | A little easier, from the Original |
| `ease` | Easy, from the hands that follow the band |
| `ease`, `freer` | A little easier for songs that an earlier version stored and for recordings of a piano |
| `voicing` | Fewer notes under the tune in the easier arrangements |
| `propose` | Other styles |

The left-hand patterns are made of the chords that were heard in the recording, on whole beats. Piano recordings and songs that an earlier version stored have none, so there the chords are guessed from the notes of the score. A guess takes long notes of the tune for chord tones, and plays them before the song does.

## The short version

`core/src/shorten.rs` chooses the bars that are played, by the names of the sections and by the notes:

- It has a short introduction and the first verse. Where the first chorus would begin, it goes on into the last choruses, and the recording plays from there to its own end. Nothing is added to that. Only a run over a last chord in free time is left out, and that chord is held for its bar.
- The chorus after the verse has the chords or the tune of the first one, at the same bars. One in another key has neither, so an earlier one is taken. Nothing is transposed. If the song changes its key after that, so does the short version.
- Where a tune of the verse follows itself, only the second one stays, because that one leads on. This stops at 70 seconds. The last choruses are played whole, but if they last longer than the first one, only from the section on that leaves about as many bars as that has. More than 120 seconds are too long, and then the song goes on from another chorus.
- If no chorus fits, the first one closes the song. If its last chord is not one to rest on, the next chord of the band follows. The same goes for a recording that fades out within a phrase, after its last whole phrase.
- The jumps are at bar lines. The tune runs up to them as it does in the song, with the upbeat to the first chorus, because the last one begins in the same way. A last note that is sung after the bar line is kept, and there is no jump where the next phrase would cut it short.

A song in which no chorus follows a verse has no short version.

## Judging a score

`core/examples/judge` lists the bars that a listener or player would complain about, at each stage:

| Stage | Compared with | For example |
|---|---|---|
| Heard | The pitch of the separated voice, and a person's piano version | A sung note that is missing, wrong or in another octave |
| Converted | The analysis | A figure of the band is missing, a silence is played through, the singer is covered |
| Arranged | The original score | A sung note is lost, a grip is out of reach, a repeated bar is changed differently, an easier version is not easier, the left hand of the Original jumps over an octave within half a second more than 20 times a minute |
| Shown | The written bars | A bar is not full |
| Shortened | The full song | A phrase comes twice, a jump cuts a phrase or a sung note, the end does not come to rest, or is louder than what goes before though the recording goes on |

```sh
cargo run --release -p scoregen-core --example judge song.lead.json person.piano.json song.voice.json
```

The last two files are optional. `listen/examples/hear.rs` writes the first two. The third has the pitch and the loudness of the voice alone, from any pitch tracker, see `heard.rs`. None of this is part of the app.

What a person plays is in their own time and may leave out parts of the song. `person.rs` finds its place by the tune and the chord changes, a few beats at a time, at a tempo that may drift. If the notes do not find a place, because it is another song for example, the judge says so and does not compare them.

There is no overall score, because a short figure that is missing hardly changes an average.

`core/tests/complaints.rs` uses the same judge on made-up songs in which an earlier complaint would come back. It also puts each fault into a healthy score, which the judge has to notice. See [Development](development.md#judge-real-songs) for real songs.

## Difficulty

The app estimates difficulty by simulating both hands. The number of notes is not used as the measure, because a three-note chord within the hand is about as easy as a two-note one, while an octave or a fast leap can be hard.

1. `core/src/pose.rs` finds how a hand of the player's span can hold a set of keys, and how close that brings its joints to their limits.
2. `core/src/fingering.rs` scores how usual a choice of fingers is among pianists. Its weights were fitted to printed fingerings.
3. `core/src/playing.rs` combines both. For each hand, dynamic programming finds the usual fingers that do not strain it. The effort of a chord or note is the largest share of a limit that it takes: opening the hand, moving in time, or striking again in time.
4. `core/src/hand.rs` takes the hardest moment of each two-second window. The difficulty is the mean of the hardest 10% of the windows, scaled to at most 20. The limits in the model are those of amateurs, and 20 stands for 1.72 times these, the median of classical pieces with the highest published grade. This only sets the scale of the number that is shown. The easier arrangements aim at shares of the limits (see below). On top comes a small cost each time that a hand goes to keys that it cannot reach from where it is, also when there is time: the player has to look for them and may miss them. It grows with the logarithm of the way, as in Fitts's law. Nobody has measured how large it is at the piano. The amount was chosen by comparing the numbers of about 250 classical pieces with their published grades: with it they follow the grades better, among hard pieces above all, and among easy ones it changes little.

To see the hands play in 3D, run the following command and open the page that it writes. The page loads three.js from the internet.

```sh
cargo run --release -p scoregen-core --example hand
```

### What the player can show or hide

The **View** button of the editor shows or hides chord names, finger numbers and section letters. The choice holds for all songs and for the files that are saved. Each of the three is stored only once the player has changed it, so that what is shown at first can still change for everybody else. A score that lacks the chords or the sections for one of them says why (`Lacking` in `app/src/library.rs`). A new score is only suggested if one is on offer and chords were heard in the recording.

### Finger numbers

If the player wants them, `core/src/finger_numbers.rs` prints the fingers of this model for the hand span in the settings. It follows printed music, where a number says where the hand goes and the rest follows from it. The first note, and the first after a rest of a beat, get one. After that, a note gets one only if another finger lies over its key than readers would expect from the notes before: where the thumb passes under, where the hand moves or opens, or where a key is struck again with another finger. A chord gets none if it is no wider than a fifth, or if the thumb and the little finger take its outer keys. A move that was there in the last four bars gets none either.

### Chord names

`core/src/chord_names.rs` names the chords that the chord model heard, in the key of the bar. At nine in ten chord changes the lowest note of pianists who play the song is the root or the bass of the name. Without heard chords, as in piano recordings, the app guesses chords from the notes for its accompaniment. That guess is not printed: made from one pianist's notes, it fits the lowest note of another at only 73% of its changes, and it has the root of the heard chord at only two thirds.

Notes outside the key take their letters from the heard chord they belong to (`core/src/spelling.rs`): G sharp in E, A flat in F minor. Diminished and augmented chords don't decide, as any of their tones could be the root. Other notes, and all in piano recordings, are named by the notes around them. In 233 printed piano scores, 45% of the letters that guessed chords changed became wrong.

A line of the staff gets a reminder where it last had another sign outside the key, in the bar before and at most two beats ago, or in a note tied into the bar (`core/src/score.rs`), because more than half of such places have one in the same printed scores; later, in another octave or in the other staff most have none.

### Section letters

Where the section model found sections, the score has the letters of the map in the editor. `app/ui/lines.js` then chooses the lines so that as many sections as possible begin with one, without lines of one or two bars and with at most a tenth more lines than Verovio makes. On 13 songs, 99 of 112 sections after the first begin with a line instead of 28, with 5% more lines. A line for each phrase is not tried, since musicians misread more with it (see `core/src/layout.rs`). Piano recordings have no sections: the map shows eight bars each, which are only for choosing.

### Making a song easier

**A little easier** is the Original with the same strokes and smaller grips (`core/src/in_place.rs`), for when the Original is too much and should still sound like itself. By the hand model, opening the hand is what most of the Original's effort goes into. On graded pieces that weight could not be confirmed against a smaller one, so this is no promise of how much easier it gets.

- In both hands a stroke of three keys, or one wider than a sixth, becomes two keys within a sixth: the tune or the bass, and another key that is there already, the third first. If there is none, one key stays. A hand of any span that the app offers reaches a sixth.
- Where the left hand is spread over more than an octave within a chord, it plays the same rhythm between the bass and the octave above. What was higher is not lower now, two keys stay two, and a key outside the chord still leads on.
- The last stroke before a bass that is more than an octave away in less than half a second is the nearest key of the chord, which may be its bass.
- If all this loses the third that the chord had, it comes back on the second stroke.
- Where the left hand would come to a key that the right one still holds, it takes the next free key of the chord below. A key that the left hand holds ends where the right one strikes it.

It doesn't ask the hand model, so that a bar becomes what its chord, its figure and the next bass make of it, and equal bars stay equal. It needs the heard chords and a composed Original. Songs that an earlier version stored and recordings of a piano still get the version that was there before, called the older one here.

`core/src/ease.rs` makes the older one and **Easy** with the hand model. The older one aims at an effort 0.1 below that of the song, within 0.6 and 0.75 of the limits. **Easy** aims at 0.6, and goes down to 0.5 only if it would otherwise be hardly easier than the older one, because a low aim costs rhythm. Each changes only what is above that, and the same way in every bar with that rhythm. The tune and the first bass note of each bar stay.

In every arrangement, bars that are the same in the original have the same accompaniment (`changed_alike` in `core/src/stages.rs`). What surrounds a bar would otherwise decide which of its notes stay. That also holds where an instrument repeats what was sung.

No arrangement and no proposal moves, doubles or leaves out a sung note. The proposals put the sung notes back where they were written (`with_sung` in `core/src/propose.rs`), whatever their figure does. Only the notes of instruments between sung phrases are moved to eighths.

Accompaniment that has to be softer than the tune is hard to play, most of all within one hand. Before anything else, `core/src/voicing.rs` therefore leaves out notes that are struck together with the tune, so that the accompaniment is softer by itself. The older one loses only right-hand tones that sound in another octave as well. **Easy** also loses the doubled octaves and spare fifths of the left hand, and where a stored song still has other right-hand tones, those too, unless the chord would lose its third or the note of the tune is long. What remains may then be struck closer to the force of the tune, and the balance stays that of the recording.

What the band plays between the lines of the tune is hard to read for a hobby player, even where it is easy for the hand. So `core/src/compose.rs` leaves out of these two versions all but its top line, and the chord notes under short notes of the tune.

The right hand of **Easy** has one key at a time (`alone`). While somebody sings, it plays what is sung and nothing else, because a player who wants something easy rather has the tune alone than tones around it. Where nobody begins a note for three beats or more, it has the top line of the band as it was heard, up to the singer's next note. Nothing is made up there, not even a plain chord, because the song would be hard to recognise by it. What lies more than an octave below the tune on both sides is left to the left hand. What begins under a held note of that line is left out (`one_voice`). The song says which notes the left hand of **Easy** has (`Song::easy_left`). Guessed from what is in reach, a line below the middle would change hands and push out the bass. Of a run that is quicker than hands get from key to key, the first note in each eighth is held. With one note a beat, such a place could no longer be recognised, because the run is often the tune of an interlude. A sung run stays as it is.

The model finds slow leaps easy, because there is time for them. But a player who wants something easy has to look for the keys after each of them. So the left hand of **Easy** first gets one place for each bar, from a key to its octave, and that of the older one gets one for each chord, without a way back within the bar. Of all places it takes the one where the least is lost: the bass keeps its name and rarely goes up an octave, the other notes come down to it and stay above it, and a third that would be muddy down there loses one of its notes. Repeating a key quickly, where the original has another octave, and leaping over more than an octave to a neighbouring stroke count as losses too, a leap the more the quicker and the wider it is. Bars that stay in one place already are not touched.

Of the changes that then help enough, it takes the one that helps most:

- Play an octave as a single note.
- Play the outer tones of a repeated chord on the beat and an inner tone after it. The rhythm and the harmony stay, and each finger gets twice the time.
- Let the last chord ring instead of striking it again.

The search for a place sees one kind of bar at a time, and the leaps that it leaves are mostly those into the next bar. So at the end the weaker end of each leap over more than an octave within half a second is left out (`without_fast_leaps` in `core/src/stages.rs`), in bars that are the same alike. Nothing of the tune goes by that, nor what begins a bar or a chord.

A version is as hard as its harder hand, which mostly is the right one with the tune. So for the older one `core/src/freer.rs` makes a second left hand that only has to be as easy as the whole version, and takes from it the passages of four bars that keep the rhythm of the song, as long as the passage gets no more quick leaps by that. Players feel those as hardest. Songs from before there was a composed Original do without it, so that they open as they did. **Easy** does without it, because there fewer notes matter more than the rhythm.

What is too fast in the tune itself is left alone. Only a slower tempo helps there.

### What has been checked

- The model starts to reach an octave, a ninth and a tenth at the hand spans that Boyle et al. report. One constant was set for this.
- On music that was not used for fitting, about 73% of the fingers match the printed ones.
- For 45 synthetic songs, the easier versions never came out harder than the original.

### Limitations

- The limits for moving the hand, the resting position of the joints and the strike rate of the thumb are estimates.
- On about 250 classical pieces with published grades, the rank correlation was 0.76. Counting the strokes helped about as much as the cost of far keys. The number is a rough estimate, so do not compare different pieces by it. It is meant for versions of the same song.
- Coordination between the hands, fatigue and keys that are held down are not modelled.

## User interface

If the first bar is shorter than most others, it is an upbeat: it has the meter of the song and is not counted. MusicXML gives it the number 0 and marks it as `implicit`, and the editor counts in the same way.

The interface in `app/ui` uses plain JavaScript modules without a build step. Verovio renders the MusicXML as SVG. The PDF is generated from SVG rendered in the same way, so it matches the screen.

### Localization

Texts are stored in `app/ui/locales/<language>.json`. Rust code returns message keys such as `error.save`, never display text. `core/tests/texts.rs` fails if a key is missing or unused, if placeholders differ between languages, or if the source contains Korean or Japanese text.

### New versions

At the start, at most once a day, the app asks GitHub's API for the latest release (`app/src/update.rs`). The API is documented to leave out drafts and pre-releases, while the page `releases/latest` is only documented as a link. If there is no answer or an odd one, nothing is said. GitHub allows 60 such requests an hour for one address, so in a large network the app may learn of a version a day later. The app never downloads or replaces itself, since the files are not signed. It opens the page of the release, whose address it makes from the version number.

### Writing a song anew

What was heard in a recording is kept, so a new release that writes other notes can make the score of an older song again in less than a second. `core/src/build.rs` has a number for the way in which scores are written, which is raised by hand, and each song has the number with which its score was written. If that is lower, the editor offers a new score in a line that can be dismissed until the number rises again. If a file with what was heard is missing, as in songs from before the band was heard part by part, the recording is heard again, and the line says that this takes minutes.

The user chooses whether the earlier scores stay. An arrangement only fits the score it was made from, so saved arrangements always stay together with theirs, and an overwritten score that has some is only hidden. It goes with the last of them. Scores made before 0.1.3 are called `full-old` and `short-old`, later ones have the version of the app in place of `old`, as in `full-v0.1.3`.

Until the new score is there, the song stays as it is. Then it takes more than one step to exchange them, in this order:

1. The new score is written to `analysis-next.json`, and what is to be done to `next.json`. From here on, the exchange is finished at the next start if the app is ended.
2. The earlier scores are put in folders of their own. Their files are hard links, which take no space, or copies where the file system has no links.
3. The new score takes the place of `analysis.json`, the choices made for the earlier one are deleted, and `song.json` is written.
4. `next.json` is deleted.

Earlier versions of the app ignore the folders. They open such a song with its new score and do not show what was made from the earlier ones, which is there again in a later version.

## Data storage

Songs and settings are stored in the app data folder (`%APPDATA%\dev.pianosh.app` on Windows).

| Path | Content |
|---|---|
| `songs/<id>/audio.*` | Copy of the imported audio |
| `songs/<id>/song.json` | Title, type, and which version of the app made the score |
| `songs/<id>/heard-*.json` | Cached analysis results |
| `songs/<id>/analysis.json` | Generated score |
| `songs/<id>/full.json`, `short.json` | Saved arrangements of the full and the shortened song, and the changes that are not saved yet |
| `songs/<id>/full-old/`, `short-old/`, `full-v0.1.3/`, … | `analysis.json` and `full.json` or `short.json` of an earlier score. With a file `hidden`, only its arrangements are shown |
| `songs/<id>/analysis-next.json`, `next.json` | A new score, until it is in its place |
| `songs/hand.json` | Hand span |
| `songs/finger-numbers.json`, `songs/chord-names.json`, `songs/section-letters.json` | Whether scores have finger numbers, chord names and section letters |
| `update.json` | When the app last looked for a new version, and what it found |
| `window.json` | Position and size of the window, and whether it was maximized |
| `models/` | Downloaded weights of the models |

## Tests

The tests of `core` are one program (`core/tests/main.rs`), because they share the grips of the hand, which take most of the time to find.

| Location | Purpose |
|---|---|
| `core/tests/golden/` | Regression data generated from synthetic songs |
| `core/tests/complaints.rs` | What listeners and players have complained about does not come back |
| `core/tests/ease.rs` | Vocal notes are kept, and grips fit the hand |
| `core/tests/texts.rs` | Localization |

## References

What the app and the numbers in its code rest on.

### Listening

- Jiang, J., et al. (2026). [SheetSage2: Coherent Lead-Sheet Transcription with Synthetic Supervision](https://arxiv.org/abs/2610.05336). *arXiv*. The model that hears the melody, chords, beats and sections of songs.
- Yuan, R., et al. (2026). [YuE2: Unifying Symbolic and Audio Music Generation at Frontier Quality](https://arxiv.org/abs/2609.33757). *arXiv*. The paper that the authors of MERT-v2, the encoder of SheetSage2, ask to cite for it.
- anime-song (2026). [SheetSage2-Refined](https://github.com/anime-song/SheetSage2-Refined). The model that hears the bars of piano recordings, and the search for them. There is no paper.
- Foscarin, F., Schlüter, J., & Widmer, G. (2024). [Beat this! Accurate beat tracking without DBN postprocessing](https://arxiv.org/abs/2407.21658). *ISMIR*. The beats of piano recordings.
- Rouard, S., Massa, F., & Défossez, A. (2022). [Hybrid Transformers for Music Source Separation](https://arxiv.org/abs/2211.08553). *arXiv*. HTDemucs, which takes a band apart.
- Yan, Y., Cwitkowitz, F., & Duan, Z. (2021). [Skipping the Frame-Level: Event-Based Piano Transcription With Neural Semi-CRFs](https://proceedings.neurips.cc/paper/2021/hash/ac53fab47b547a0d47b77e424cf119ba-Abstract.html). *NeurIPS*. How Transkun finds whole notes.
- Yan, Y., & Duan, Z. (2024). [Scoring Time Intervals using Non-Hierarchical Transformer For Automatic Piano Transcription](https://arxiv.org/abs/2404.09466). *ISMIR*. The version of Transkun that the app uses.
- McFee, B., et al. (2015). [librosa: Audio and Music Signal Analysis in Python](https://proceedings.scipy.org/articles/Majora-7b98e3ed-003). *SciPy*. When notes begin and how loud it is are computed in the same way.
- Foscarin, F., et al. (2020). [ASAP: a dataset of aligned scores and performances for piano transcription](https://archives.ismir.net/ismir2020/paper/000127.pdf). *ISMIR*. Its performances in free time served to set and check the search for beats. Its scores are among the pieces with grades, see below.

### Arrangement and score

- Wang, Z., et al. (2020). [POP909: A Pop-song Dataset for Music Arrangement Generation](https://arxiv.org/abs/2008.07142). *ISMIR*. Figures of the left hand, and arrangements to compare with.
- Friberg, A., & Sundström, A. (2002). [Swing Ratios and Ensemble Timing in Jazz Performance](https://afrigal.online/wp-content/uploads/2021/05/Friberg-Sundstrom-2002-swing-musperc-final.pdf). *Music Perception*. The shortest note of a swung pair, about 0.1 seconds.
- Clark, M. [The Pedals](https://openbooks.library.baylor.edu/pianobasics/chapter/pedal/). *Baylor Piano Basics*. Changing the pedal so that harmonies do not blur.
- Stenberg, A., & Cross, I. (2019). [White spaces, music notation and the facilitation of sight-reading](https://doi.org/10.1038/s41598-019-41445-1). *Scientific Reports*. White gaps between short groups of notes.

### Fingers and difficulty

- Parncutt, R., Sloboda, J. A., Clarke, E. F., Raekallio, M., & Desain, P. (1997). [An Ergonomic Model of Keyboard Fingering for Melodic Fragments](https://static.uni-graz.at/fileadmin/_Persoenliche_Webseite/parncutt_richard/Pdfs/PaSlClRaDe97_FingeringModel.pdf). *Music Perception*. How far two fingers reach apart.
- Lafferty, J., McCallum, A., & Pereira, F. (2001). [Conditional Random Fields: Probabilistic Models for Segmenting and Labeling Sequence Data](https://repository.upenn.edu/items/c9aea099-b5c8-4fdd-901c-15b6f889e4a7). *ICML*. The kind of model that chooses the finger numbers.
- Fitts, P. M. (1954). [The information capacity of the human motor system in controlling the amplitude of movement](https://doi.org/10.1037/h0055392). *Journal of Experimental Psychology*. Why the logarithm of the way to a far key counts.
- G. Henle Verlag. [Levels of difficulty](https://www.henle.de/en/levels-of-difficulty/). The published grades of classical pieces that set the scale of the difficulty.

### The hand

The hand model is built on these measurements:

- Buryanov, A., & Kotiuk, V. (2010). [Proportions of Hand Segments](https://doi.org/10.4067/S0717-95022010000300015). *International Journal of Morphology*. Lengths of the bones.
- Barakat, M. J., Field, J., & Taylor, J. (2013). [The range of movement of the thumb](https://doi.org/10.1007/s11552-013-9492-y). *Hand*.
- Latz, D., et al. (2019). [Influence of Wrist Position on the Metacarpophalangeal Joint Motion of the Index Through Small Finger](https://doi.org/10.1177/1558944717736823). *Hand*. How far the fingers spread.
- B K, M. I., et al. (2024). [The Normal Active Range of Motion of the Index, Middle, Ring, and Little Fingers in a Sample of Indian Population](https://doi.org/10.1055/s-0044-1788593). *Indian Journal of Plastic Surgery*. How far the fingers bend.
- Lendner, N., et al. (2019). [Utility of the iPhone 4 Gyroscope Application in the Measurement of Wrist Motion](https://doi.org/10.1177/1558944717730604). *Hand*. How far the wrist turns.
- Mentzel, M., et al. (2011). [The dynamics of motion sequences of the finger joints during fist closure](https://doi.org/10.1055/s-0031-1271804). *Handchirurgie, Mikrochirurgie, Plastische Chirurgie*. How the last two joints of a finger bend together.
- Kimoto, Y., Oku, T., & Furuya, S. (2019). [Neuromuscular and biomechanical functions subserving finger dexterity in musicians](https://doi.org/10.1038/s41598-019-48718-9). *Scientific Reports*. Strike rate of each finger, read from a figure.
- Furuya, S., Oku, T., Miyazaki, F., & Kinoshita, H. (2015). [Secrets of virtuoso: neuromuscular attributes of motor virtuosity in expert musicians](https://doi.org/10.1038/srep15750). *Scientific Reports*. Strike rate of chords.
- Boyle, R., Boyle, R., & Booker, E. (2015). [Pianist Hand Spans: Gender and Ethnic Differences and Implications for Piano Playing](https://paskpiano.org/wp-content/uploads/2023/10/Boyle-Boyle-Booker-_APPCA-2015_Dec-2015.pdf). *12th Australasian Piano Pedagogy Conference*. Which intervals a hand span reaches.
