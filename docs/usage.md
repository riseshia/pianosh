# User guide

[日本語](usage.ja.md)

This guide covers adding a recording, choosing an arrangement, and exporting the score.

## Before you start

| | |
|---|---|
| Audio formats | mp3, wav, flac, m4a, ogg |
| Model download | 3 GB, once, before the first analysis |

The app gets the models from the addresses where their authors publish them. Two of them, SheetSage2 and MERT-v2-FullSong, are licensed under CC BY-NC 4.0 and may not be used commercially.

To see how much space the models take, or to delete them, click **Settings** on the song list.

Audio is processed on your computer and is not uploaded.

## Install the app

Download the app from [Releases](https://github.com/riseshia/pianosh/releases).

| System | File |
|---|---|
| Windows | `…-windows-x86_64.exe` |
| Mac with Apple silicon | `…-macos-aarch64.zip` |
| Mac with an Intel processor | `…-macos-x86_64.zip` |

**Windows:** Open the file and follow the installer. If Windows shows a warning because it does not know the app, click **More info** > **Run anyway**.

**macOS 14 or later:** The app for macOS has not been tested yet. Open the zip file and move the app to **Applications**. macOS blocks the first start, because the app is not registered with Apple:

1. Open the app and close the message.
2. Open **System Settings** > **Privacy & Security** and click **Open Anyway** next to the name of the app.
3. Confirm that you want to open it.

## Set your hand span

Difficulty ratings and the **A little easier** and **Easy** arrangements depend on your hand span. The default is 20 cm.

1. Spread one hand as wide as possible. Measure from the tip of the thumb to the tip of the little finger.
2. On the song list, click **Settings**.
3. Enter the length under **Hand span** (14–28 cm).

![Settings screen](images/settings.png)

## Add a song

1. Drop an audio file on the song list, or click the drop area and choose a file.
2. The first time, the app asks to download its models. Review the terms and agree. If you cancel, nothing is analysed until you click **Download models** next to the song.
3. When the analysis finishes, click **Open**.

![Song list](images/songs.png)

The app detects the type of music, which determines the result:

| Type | Result |
|---|---|
| Piano recording | A transcription of the performance |
| Instrumental | A piano arrangement |
| Song with vocals | A piano arrangement with the vocal melody in the right hand |

To correct the type, select another one from the list next to the song.

To create an accompaniment without the vocal melody, clear **Include the vocal melody in the score** before adding the song. For a song already in the list, click **Leave out vocals**.

> [!WARNING]
> Changing the type, **Arrange again**, **Leave out vocals** and **Add vocals** delete all arrangements of the song.

## Choose an arrangement

1. Select an arrangement in the right panel. The score shows a preview, with changed notes in orange.
2. Compare it with the current version: switch between **Now** and **Changed**, and click **Listen** to play it.
3. Click **Apply to Whole song**.

![Previewing "A little easier"](images/compare.png)

Changes to the original are saved as a new version. To switch versions, use the list at the top. To rename, copy or delete a version, click **···**.

### Arrangements

| Name | Right hand | Left hand |
|---|---|---|
| Original | Unchanged | Unchanged |
| A little easier | Hard places simplified | Hard places simplified |
| Easy | More places simplified | More places simplified |
| Very easy | Melody and few other notes | Reduced further |
| Bass only | Unchanged | One low note per chord |
| Held | Melody and some of the other notes | Sustained chords |
| Oom-pah | Melody and some of the other notes | Alternating bass and chord |
| Broken | Melody and some of the other notes | Broken chords |

The number next to each arrangement is its estimated difficulty. It goes up to 20, and higher is harder. Use it to compare versions of the same song.

## Change a single section

1. Click a section in the bar at the top, or a measure in the score. Sections with the same letter have the same melody. **Listen** then plays that section, or from that measure to the end. **Pause** keeps the place, and the square button next to it goes back to the start.
2. To leave other sections with the same melody unchanged, clear **Change all … places with this melody**.
3. Select an arrangement and click **Apply**.

![A section selected together with its repeat](images/section.png)

Sections also have **Other styles**, which are alternative accompaniments. Click **Show more styles** to generate three more.

## Export the score

| Format | Command | Use |
|---|---|---|
| PDF | **Save PDF** | Printing on A4 |
| MusicXML | **···** > **Save MusicXML** | Editing in notation software such as MuseScore |

To edit the title and composer, click **···** > **Details**.

## Shortcuts

| Action | Input |
|---|---|
| Play or stop | Space |
| Play from a measure | Double-click the measure |
| Cancel the preview | Esc |
| Undo | Ctrl+Z |
| Redo | Ctrl+Y or Ctrl+Shift+Z |
