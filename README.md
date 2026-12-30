# pianosh

A desktop app that turns audio recordings into piano sheet music and arranges it to suit the player.

Homepage: [English](https://riseshia.github.io/pianosh/), [日本語](https://riseshia.github.io/pianosh/ja/)

- Transcribes piano recordings, and arranges songs and instrumental music for piano
- Offers arrangements at several difficulty levels, for the whole song or a single section
- Takes the player's hand span into account
- Exports PDF and MusicXML
- Processes audio locally

![Comparing an arrangement with the original](docs/images/compare.png)

## Download

Download the zip file for Windows from [Releases](https://github.com/riseshia/pianosh/releases), extract it and start `pianosh.exe`. There is nothing to install. The [user guide](docs/usage.md#get-the-app) has the details.

The first release is in preparation. It will also contain an app for Macs with Apple silicon (M1 or later) and macOS 14 or later, which has not been tried on a Mac yet.

## Documentation

- User guide: [English](docs/usage.md), [日本語](docs/usage.ja.md)
- For contributors: [Design](docs/design.md), [Development](docs/development.md)

## License

The source code is licensed under the [MIT License](LICENSE). Bundled components and the models that the app downloads have their own licenses, listed in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md). Two of the models (CC BY-NC 4.0) do not permit commercial use.
