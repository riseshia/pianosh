# User guide

[日本語](usage.ja.md)

This guide covers adding a recording, choosing an arrangement, and exporting the score.

## Before you start

| | |
|---|---|
| System | Windows 10 or 11 (64-bit), or a Mac with Apple silicon and macOS 14 or later. It has been tried on Windows 11 and on a Mac with an M1 and macOS 26 |
| Audio formats | mp3, wav, flac, m4a, ogg |
| Model download | 3 GB, once, before the first analysis |
| Graphics card | recommended, with 4 GB or more of VRAM, the memory of the card itself. On Windows it must support DirectX 12. A Mac with Apple silicon has what is needed |
| Memory (RAM) | 16 GB recommended |

Converting a song usually takes a few minutes. Without a graphics card, the app uses the CPU, and a song can take more than 10 minutes. The analysis then uses the ordinary memory (RAM) in place of VRAM. Graphics cards weaker than recommended have not been tested.

The app gets the models from the addresses where their authors publish them. Three of them, SheetSage2, MERT-v2-FullSong and SheetSage2-Refined, are licensed under CC BY-NC 4.0 and may not be used commercially. SheetSage2-Refined finds the bars of piano recordings. Versions before 0.1.2 did not have it. After an update from one of them, the app does not ask for it by itself: a line in the song list offers it (8 MB) as soon as there is a piano recording in the list. Without it, piano recordings are still converted, but the bars may be less accurate. To use it for a song that is already in the list, convert the song again.

To see how much space the models take, or to delete them, click **Settings** on the song list. The settings also show whether songs are analysed on the graphics card or on the slower CPU.

Audio is processed on your computer and is not uploaded. The app goes online to download the models, and at most once a day to ask GitHub whether there is a new version.

## Get the app

Open the [latest release](https://github.com/riseshia/pianosh/releases/latest) on GitHub and download the file for your system. The files are under **Assets**, at the end of the page.

| System | File |
|---|---|
| Windows | `…-windows-x86_64.zip` |
| Mac | `…-macos-aarch64.zip` |

A Mac needs Apple silicon, that is, an M1 chip or a later one.

**Windows:** The app needs no installation. It runs from its folder.

1. Right-click the zip file and click **Extract All**. Started from inside the zip file, the app cannot analyse songs.
2. Move the extracted **pianosh** folder to where you want to keep it, such as **Documents**.
3. Open the folder and double-click **pianosh** (`pianosh.exe`). Leave the other files next to it.
4. Windows may show the message "Windows protected your PC", because the app is not signed. Click **More info** > **Run anyway**.

On some computers, Windows 11 has **Smart App Control** turned on. It may block apps that are not signed, without a way to allow a single one. If it blocks pianosh, the app only starts after you turn Smart App Control off for the whole computer, in **Windows Security** > **App & browser control**. That also takes its protection from everything else, so think about whether you want this.

If no window appears, your Windows may lack a part that the app needs, the WebView2 Runtime: [download it from Microsoft](https://go.microsoft.com/fwlink/p/?LinkId=2124703), open the file, and start pianosh again.

**macOS 14 or later:** Open the zip file and move the app to **Applications**. macOS blocks the first start, because the app is not registered with Apple:

1. Open the app. macOS says that it could not verify the app. Click **Done**, not **Move to Trash**, which would delete it.
2. Open **System Settings** > **Privacy & Security** and click **Open Anyway** next to the name of the app.
3. Confirm that you want to open it.

### Hear of new versions

When a new version is out, the song list says so. Click **Open download page** to get it, or **Dismiss** to hide the line until the next version. The app does not update itself.

To look at any time, click **Settings** on the song list, then **Check for updates**. If the app should not look by itself, clear **Check for a new version when the app starts** there. The app only asks GitHub which version is the latest, and sends nothing about your songs.

### Update or remove the app on Windows

To update, close the app, delete the **pianosh** folder and put the one from the new zip file in its place. Your songs and settings are kept.

To remove the app, close it and delete the **pianosh** folder. Your songs, settings and the models stay on the computer. To delete them too, press Windows+R, enter the location, and delete the folder **dev.pianosh.app** there. Do this for both locations:

| Location | What the folder contains |
|---|---|
| `%APPDATA%` | Songs, models, and settings such as the hand span |
| `%LOCALAPPDATA%` | The chosen language and data of the app's window |

## Set your hand span

Difficulty ratings and the **Easy** arrangement depend on your hand span. The default is 20 cm.

1. Spread one hand as wide as possible. Measure from the tip of the thumb to the tip of the little finger.
2. On the song list, click **Settings**.
3. Enter the length under **Hand span** (14–28 cm).

![Settings screen](images/settings.png)

## Add a song

1. Drop an audio file on the song list, or click the drop area and choose a file.
2. The first time, the app asks to download its models. Review the terms and agree. If you cancel, nothing is analysed until you click **Download models** next to the song.
3. When the analysis finishes, click **Open**. To stop it before that, click **Cancel**. What was downloaded or found out until then is used when you click **Analyse**.

![Song list](images/songs.png)

The app detects the type of music, which determines the result:

| Type | Result |
|---|---|
| Piano recording | A transcription of the performance |
| Instrumental | A piano arrangement |
| Song with vocals | A piano arrangement with the vocal melody in the right hand |

To correct the type, click **Convert again** next to the song and select another one.

To create an accompaniment without the vocal melody, clear **Include the vocal melody in the score** before adding the song. For a song already in the list, click **Convert again** and clear it there.

> [!WARNING]
> **Convert again** deletes all versions of the song that you have saved.

### Get a new score after an update

A new version of the app may make scores in a better way. Songs that you converted before keep their score, and a line above it says that a new one can be made. In the song list, they are marked with **a new score can be made**.

Click **Make a new score** in the line and choose what happens to the existing score:

![Choosing what happens to the existing score](images/new-score.png)

- **Keep**: it stays in the list of versions beside the new one, as **Full-old** and **Short-old**. Scores made by version 0.1.3 or later have that number in place of **old**. To delete one, select it, click **···**, then **Delete**.
- **Overwrite**: it is removed.

Versions you have saved stay either way. The new score is usually there within seconds. If the recording has to be analysed again, which takes minutes, the line says so.

To keep the score as it is, click **Dismiss**. The line comes back when a later version makes scores in yet another way. Until then, **Convert again** still makes a new score, but deletes the versions you have saved.

### Manage a long list

The list shows 20 songs on a page, the newest first. While songs are being converted, a line above the list says how many are left.

To delete several songs, or to convert them again:

1. Click **Select** above the list.
2. Click the songs, or tick **Select all on this page**. Songs stay selected when you go to another page.
3. Click **Delete** or **Convert again** and confirm.

Each song keeps its type and its vocals. **Convert again** passes over songs without a finished score.

## Choose an arrangement

1. Select an arrangement in the right panel. The score shows a preview, with changed notes in orange.
2. Compare it with the current version: switch between **Now** and **Changed**, and click **Listen** to play it.
3. Click **Apply to Whole song**.

![Previewing "A little easier"](images/compare.png)

### Save your changes

Click **Save** at the top right. Until then, the list of versions next to it says **Not saved**.

- The full and the short version always stay as they are. Changes to them are saved as a new version. You can give it a name, or leave the field empty to use the automatic one.
- A version of your own is updated.

Unsaved changes are still there when you go back to the song list or close the app. If you choose another version before you save, the app asks what to do with them. Undo also takes back changes that you have saved. The saved version stays the same until you save again.

To switch versions, use the list at the top. To save the changes as another version, or to rename or delete a version, click **···**.

### Arrangements

| Name | Right hand | Left hand |
|---|---|---|
| Original | Unchanged | Unchanged |
| A little easier | The same rhythm, mostly with at most two notes at once | The same rhythm, closer together and with at most two notes at once |
| Easy | The melody alone. Where nobody sings, the line that the instruments play | Single notes at an even pace |
| Held | Melody and some of the other notes | Sustained chords |
| Oom-pah | Melody and some of the other notes | Alternating bass and chord |
| Broken | Melody and some of the other notes | Broken chords |

In piano recordings, and in scores made before version 0.1.4, these two simplify the hard places instead. To get the new ones for a song, [make a new score](#get-a-new-score-after-an-update). This does not change piano recordings.

The number next to each arrangement is its estimated difficulty. It goes up to 20, and higher is harder. Use it to compare versions of the same song.

## Change a single section

1. Click a section in the bar at the top, or a measure in the score. Sections with the same letter have the same melody. **Listen** then plays that section, or from that measure to the end. **Pause** keeps the place, and the square button next to it goes back to the start.
2. To leave other sections with the same melody unchanged, clear **Change all … places with this melody**.
3. Select an arrangement and click **Apply**.

![A section selected together with its repeat](images/section.png)

Sections also have **Other styles**, which are alternative accompaniments. Click **Show more styles** to generate three more.

## Choose what the score shows

Click **View** at the top right, the button with the eye, and tick what you want to see. In a narrow window the button has only the eye. The choice applies to all songs, and to the PDF and MusicXML files that you save.

| Name | What you see |
|---|---|
| Chord names | Names such as C, Am or G/B above the score, where the chord changes. Each holds until the next one. The app hears the chords in the song, so a few may be wrong |
| Finger numbers | Which fingers to use, only where the hand moves or the fingers do not simply run on. The app guesses them for your [hand span](#set-your-hand-span), so use others where they feel wrong |
| Section letters | A letter in a box where a section begins, as in the bar at the top of the window. Where it fits, a new line begins there too |

Chord names and section letters are on at first. Piano recordings have neither. If a score cannot show one of them, the line under its name says why.

## Export the score

| Format | Command | Use |
|---|---|---|
| PDF | **···** > **Save PDF** | Printing on A4 |
| MusicXML | **···** > **Save MusicXML** | Editing in notation software such as MuseScore |

The file contains the changes that you have applied, saved or not. To change the title of the song, click **···** > **Rename song**.

## Shortcuts

| Action | Input |
|---|---|
| Play or stop | Space |
| Play from a measure | Double-click the measure |
| Cancel the preview | Esc |
| Save the changes | Ctrl+S (Mac: Cmd+S) |
| Undo | Ctrl+Z (Mac: Cmd+Z) |
| Redo | Ctrl+Y or Ctrl+Shift+Z (Mac: Cmd+Shift+Z) |
