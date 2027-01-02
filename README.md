# Echofern

Echofern is a native Rust desktop music player with a Spotify library, search, queue, playback controls and a local YouTube playlist library. It is an independent fork of [Mystify](https://github.com/Angelydapeely56/Mystify/tree/825476b36dd9115a963ce6c726add27fe5584a56) v0.10.6. It is unaffiliated with Spotify, Google and YouTube.

[Download Echofern](https://github.com/Ryan-Khan/Echofern/releases/latest) · [Pixel icon pack](https://github.com/Ryan-Khan/Echofern/releases/latest/download/Echofern-icons.zip) · [Performance measurements](https://github.com/Ryan-Khan/Echofern/blob/main/docs/performance/README.md)

![Echofern playing surface in Studio 95](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/studio-home.png)

[Classic player](docs/echofern/classic-home.png) · [Catalog search](docs/echofern/catalog.png)

## Choose your download

| System | Echofern 0.11.5 |
| --- | --- |
| Linux x86-64 | [Debian package](https://github.com/Ryan-Khan/Echofern/releases/download/v0.11.5/echofern_0.11.5_amd64.deb) or [portable archive](https://github.com/Ryan-Khan/Echofern/releases/download/v0.11.5/echofern-linux-x86_64.tar.gz) |
| Windows x64 | [Portable EXE](https://github.com/Ryan-Khan/Echofern/releases/download/v0.11.5/Echofern-0.11.5-Portable.exe). Windows may warn about an unknown publisher. |
| macOS Intel and Apple silicon | [Universal ZIP](https://github.com/Ryan-Khan/Echofern/releases/download/v0.11.5/Echofern-0.11.5-macos-universal.zip). Extract and move Echofern to Applications. This ad-hoc signed build lacks Apple notarization. |
| Android 8+ | [Signed APK preview](https://github.com/Ryan-Khan/Echofern/releases/download/v0.11.5/Echofern-0.11.5-Android.apk). Download future APKs manually. |

### Android preview

The Android app plays local music and supports Spotify search and library import with a Spotify client ID and the redirect URI `echofern://callback`. It reads all available pages of liked songs and playlist names. Paste song titles as `Artist - Title` or `Title | Channel` to match against local files and synced likes. A connected Spotify account also checks the catalog for missing songs. Open a YouTube list in Library to refresh it. For pasted titles this rechecks the saved titles. For playlist links it reads YouTube again. Importing a public YouTube playlist by link requires a YouTube Data API key. Google account sync and the desktop streaming player are desktop features.

<details>
<summary>Windows, macOS and Android screenshots</summary>

The desktop captures use a demo library on Windows and macOS. Android runs in an emulator.

| Windows | macOS |
| --- | --- |
| ![Windows home](docs/echofern/windows/studio-home.png) | ![macOS home](docs/echofern/macos/studio-home.png) |
| ![Windows playlist refresh](docs/echofern/windows/youtube-tracks.png) | ![macOS playlist refresh](docs/echofern/macos/youtube-tracks.png) |
| [Preview songs](docs/echofern/windows/youtube-preview.png) · [Mix playlists](docs/echofern/windows/youtube-mix.png) | [Preview songs](docs/echofern/macos/youtube-preview.png) · [Mix playlists](docs/echofern/macos/youtube-mix.png) |

<img src="docs/echofern/android/Studio-95.png" alt="Android home" width="250"> <img src="docs/echofern/android/Tab-Search.png" alt="Android search" width="250"> <img src="docs/echofern/android/Tab-Library.png" alt="Android library" width="250">

[Now playing](docs/echofern/android/Now-Playing.png) · [Sunset FM](docs/echofern/android/Sunset-FM.png) · [Pine Bay](docs/echofern/android/Pine-Bay.png)

</details>

## Start listening on desktop

Use **Ctrl+K** or the top search bar to search Spotify across songs, artists and albums. **Play results** starts at the first playable song and queues the search results. Choose **Tracks** for a longer list. Use **Library Search** in the sidebar to filter saved items. While Spotify searches the catalog, Echofern can show matching songs from your local cache. Catalog availability and playback depend on Spotify account access and region.

### Linux installation

Both Linux downloads require x86-64 Linux with glibc 2.43 or newer, such as Ubuntu 26.04. Check with `getconf GNU_LIBC_VERSION`. For older systems, build from source using the steps below.

On Ubuntu or Debian, open a terminal in the download directory and run

```sh
sudo apt install ./echofern_0.11.5_amd64.deb
echofern
```

You can also launch Echofern from the applications menu. To run without installing, extract the portable archive to an empty folder and run `./echofern` there. Both builds need Linux system libraries, a working graphics driver, a desktop session and an audio output. See the build section for dependencies. The portable build uses the same profile as the installed version. Updates are manual.

Sign in to Spotify in Echofern. Under **Devices**, select **This computer** for local audio. Availability depends on your account, plan, region and the upstream client's compatibility with Spotify. Some features require Premium.

## App updates

For automatic Linux updates, extract the portable archive and run the following from its directory.

```sh
install -Dm755 echofern "$HOME/.local/bin/echofern"
"$HOME/.local/bin/echofern"
```

That copy checks [Ryan-Khan/Echofern releases](https://github.com/Ryan-Khan/Echofern/releases) at startup and every six hours while open. Echofern checks the Linux binary against the release SHA256SUMS file and GitHub asset digest, then replaces the executable atomically. Reopen the app to run the new version. Downloads trust the publisher of this repository. Set `ECHOFERN_NO_AUTO_UPDATE=1` before launching to disable background downloads. Debian packages and portable copies outside that path are updated manually. Source commits and prereleases stay out of this channel.

## Make it yours

Choose **Liquid Glass** for a floating player or **Echofern** for a full-width player. The default Studio 95 theme uses a blue Windows 95 inspired desktop with pixel clouds, glass panels, ice-blue controls and Monocraft headings. Glass effects depend on your graphics driver. Software rendering uses simpler tints. Switch layouts and customize the font, pixel icons, wallpaper and theme in Settings. Songs without artwork get a local pixel illustration and background. The stereo display uses decorative equalizer bars.

Studio 95 starts with blue glass. The center pane keeps its grid while the library and player blur the wallpaper behind them. Turn on **Studio 95 sea glass tint** in Settings for a lighter, green-blue tint.

<details>
<summary>Preview the optional sea glass tint</summary>

![Studio 95 with sea glass on the library and player](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/sea-glass.png)

</details>

The launcher tiles and window trim take inspiration from [R36S](https://github.com/Ryan-Khan/R36S). The scattered icons and sky draw on [Kela OS](https://github.com/Ryan-Khan/Kela-OS). [Monocraft](https://github.com/IdreesInc/Monocraft) is a Minecraft-inspired typeface under the SIL Open Font License.

Pick a color at the top left of sign-in or change your theme in Settings. Pine Bay has green hills and rounded mint controls. Sunset FM has a striped sun, a city skyline and amber controls. The screenshots use sample data and a simulated pairing code.

| Pine Bay | Sunset FM |
| --- | --- |
| ![Pine Bay library](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/pine-bay-home.png) | ![Sunset FM library](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/sunset-fm-home.png) |
| ![Pine Bay pairing](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/pine.png) | ![Sunset FM pairing](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/sunset.png) |

<details>
<summary>Layouts, sign-in, playlists and the 35 pixel icons</summary>

![Choose your layout](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/choose95.png)
![Sign in](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/login.png)
![Full-width pairing](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/pairing-full.png)
![Glass pairing](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/pairing.png)
![Matched tracks](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/youtube-tracks.png)
![Full-width player](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/youtube-classic.png)
![Pixel icon pack](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/icons.png)

</details>

## Lyrics

Open the microphone on the player to see available lyrics. Coverage varies by recording. If a song has no lyrics, copy your own plain text or timed LRC lyrics and choose **Paste my lyrics**. Echofern saves up to 128 KB per track for the current account on this device. Use the remove control in the lyrics view to clear a saved copy.

## Connect your YouTube channel

![Song sync dialog](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/youtube-connect.png)

1. Sign in to Spotify on desktop. Open **YT Sync → Continue with Google** and grant read-only access in your browser. Keep the app open for the browser to return to Echofern. The release includes a desktop OAuth client. Google may limit access to approved accounts while the project is in testing. For custom builds, see the [publisher guide](docs/google.md).
2. Choose **Refresh all** to check Liked Music and playlists you own. Open a playlist in Library or choose **View all songs**. You can keep listening while matches appear.
3. For another channel’s playlist, paste a YouTube link, choose **Find songs**, then **Add to library**. Echofern remembers the link. Private or generated mixes may be unavailable.
4. Choose **Refresh** on a playlist to read it again. Echofern keeps existing songs in order, retries missing entries, then adds new matches once. When a YouTube Mix rotates or a song disappears from YouTube, saved matches stay in the local copy. **Remove copy** clears the local playlist.

| Preview the songs | Refresh a saved playlist |
| --- | --- |
| ![Automatic matching](docs/echofern/youtube-preview.png) | ![Playlist controls](docs/echofern/youtube-tracks.png) |

**Auto-sync** runs every 15 minutes while the desktop app is open. Up to four playlist reads and six Spotify searches can run concurrently. Echofern reuses saved matches, checks categories in batches of 50 and caches category data for seven days. Google playlists and pasted links use the same matching code. Reconnect only to switch accounts.

The on-device matcher compares title spelling, credits and versions. It can use previous confirmations to rank candidates. For an unresolved song, desktop refresh runs the same query as **Search** and automatically adds the playable **Best match** track or the first playable entry under **Songs**. It tries a shorter title if needed. Android takes the first playable track from its Spotify search. For fan edits or mashups, Spotify may return a different recording or one of the original songs. Review unmatched rows to search manually. Duplicate detection uses Spotify IDs and normalized title and artist metadata, with a duration check on desktop.

**Mix two playlists** interleaves tracks into a separate local playlist. Open a Spotify playlist first to make its cached tracks available on desktop. Mixes are snapshots.

| YouTube playlists | Mix two playlists |
| --- | --- |
| ![Playlist links](docs/echofern/youtube-links.png) | ![Playlist mixer](docs/echofern/youtube-mix.png) |

## What gets shared and stored

* Echofern requests [read-only YouTube access](https://developers.google.com/youtube/v3/docs/playlists/list) to list playlists owned by your channel and read their entries. Saved playlists owned by other people and special feeds may be absent. Quota limits or expired consent can interrupt sync.
* Echofern sends search terms derived from video titles and channel metadata to Spotify. It matches using track, artist and version information. Matches can be incorrect or unavailable. Deleted or private entries without usable metadata are skipped. The sync feature does not download YouTube audio or create or change cloud playlists on either service.
* Echofern uses its own Linux data directory, by default `~/.local/share/echofern` under the XDG data location. The `youtube` subdirectory contains one file per Spotify profile with the desktop client credentials, Google refresh token and local playlist data. Files have owner-only permissions and are **unencrypted**. Keep them out of shared backups.
* **Disconnect** asks for confirmation, then deletes the current profile's local YouTube data and token. To revoke Google access, also remove the app from [Google Account connections](https://myaccount.google.com/connections).

## Build from source

Use recent stable Rust and Cargo. On Ubuntu, install the usual native dependencies and a suitable Vulkan driver for your GPU.

```sh
sudo apt install build-essential pkg-config libasound2-dev libssl-dev libvulkan1 mesa-vulkan-drivers libxkbcommon0 libwayland-client0 libx11-6 libxcursor1 libxi6 libxrandr2 xdg-utils zenity ca-certificates
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo build --locked --release -p mystify --bin echofern
./target/release/echofern
```

The Cargo package names retain their upstream identifiers. Run the focused offline tests after fetching dependencies with `cargo test --locked -p mystify --bin echofern --features lab youtube::`. Run `bash packaging/linux/package.sh` from the source root after a native release build to create both archives under `dist/` with dpkg-deb, binutils and tar.

## Publish an update

Bump the workspace version in Cargo.toml, regenerate Cargo.lock with `cargo check`, and update the heading and highlights in RELEASE_NOTES.md. Commit and push to main. On the Linux build machine run `bash packaging/linux/release.sh` to build and test locally. The maintainer can use `bash packaging/linux/release.sh --publish` with an authenticated GitHub CLI to test, package and publish the new stable version. The script checks the published commit, includes the raw executable needed by the updater and generates SHA256SUMS.

## Credits

The upstream project, contributors and third-party components retain their licenses. See LICENSE, THIRD_PARTY_LICENSES.md and licenses/ for notices and separate terms, including noncommercial terms for certain upstream components. The archived upstream documentation under docs/ describes the original application. Echofern adds a Linux package, separate profile, visual identity and the YouTube integration. Its YouTube controls are currently in English.
