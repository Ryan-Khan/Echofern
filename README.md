# Echofern for Linux

Echofern is a native Rust music player with a Spotify library, search, queue, playback controls and a local YouTube playlist library. It is an independent Linux fork of [Mystify](https://github.com/Angelydapeely56/Mystify/tree/825476b36dd9115a963ce6c726add27fe5584a56) v0.10.6. It is unaffiliated with Spotify, Google and YouTube.

[Download for Linux](https://github.com/Ryan-Khan/Echofern/releases/latest) · [Pixel icon pack](https://github.com/Ryan-Khan/Echofern/releases/latest/download/Echofern-icons.zip) · [Performance measurements](https://github.com/Ryan-Khan/Echofern/blob/main/docs/performance/README.md)

![Echofern playing surface in Studio 95](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/studio-home.png)

[Classic player](docs/echofern/classic-home.png) · [Catalog search](docs/echofern/catalog.png) · [Google sign-in setup](docs/echofern/youtube-setup.png)

## Start listening

Use **Ctrl+K** or the top search bar to search Spotify across songs, artists and albums. **Play results** starts at the first playable song and queues the search results. Choose **Tracks** for a longer list. The library magnifier filters only saved items. Catalog availability and playback depend on Spotify account access and region.

Both prebuilt downloads require x86-64 Linux with glibc 2.43 or newer, such as Ubuntu 26.04. Check with `getconf GNU_LIBC_VERSION`. For older systems, build from source using the steps below.

On Ubuntu or Debian, open a terminal in the download directory and run

```sh
sudo apt install ./echofern_0.11.1_amd64.deb
echofern
```

You can also launch Echofern from the applications menu. To run without installing, extract the portable archive to an empty folder and run `./echofern` there. Both builds need Linux system libraries, a working graphics driver, a desktop session and an audio output. See the build section for dependencies. The portable build uses the same profile as the installed version. Updates are manual.

Sign in to Spotify in Echofern. Under **Devices**, select **This computer** for local audio. Availability depends on your account, plan, region and the upstream client's compatibility with Spotify. Some features require Premium.

## App updates

For automatic updates, extract the portable archive and run the following from its directory.

```sh
install -Dm755 echofern "$HOME/.local/bin/echofern"
"$HOME/.local/bin/echofern"
```

That copy checks [Ryan-Khan/Echofern releases](https://github.com/Ryan-Khan/Echofern/releases) at startup and every six hours while open. Echofern checks the Linux binary against the release SHA256SUMS file and GitHub asset digest, then replaces the executable atomically. Reopen the app to run the new version. Downloads trust the publisher of this repository. Set `ECHOFERN_NO_AUTO_UPDATE=1` before launching to disable background downloads. Debian packages and portable copies outside that path are updated manually. Source commits and prereleases stay out of this channel.

## Make it yours

Choose **Liquid Glass** for a floating player or **Echofern** for a full-width player. The default Studio 95 theme uses a blue Windows 95 inspired desktop with pixel clouds, glass panels, ice-blue controls and Monocraft headings. Glass effects depend on your graphics driver. Software rendering uses simpler tints. Switch layouts and customize the font, pixel icons, wallpaper and theme in Settings. Songs without artwork get a local pixel illustration and background. The stereo display uses decorative equalizer bars.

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

## Connect your YouTube channel

![Song sync dialog](https://raw.githubusercontent.com/Ryan-Khan/Echofern/main/docs/echofern/youtube-connect.png)

Select **YT Sync → Continue with Google**. Echofern opens the system browser if a desktop client is configured. Choose your account and approve read-only access. **Reconnect** reuses your client and requests fresh consent. Client files can be preconfigured at `~/.config/echofern/google-client.json` on Linux or via `ECHOFERN_GOOGLE_CLIENT`.

For a first connection without a client, the button opens **Google client setup**. Echofern ships without shared Google credentials.

1. In [Google Cloud](https://console.cloud.google.com/apis/library/youtube.googleapis.com), choose or create a project and enable **YouTube Data API v3**.
2. Configure Google Auth Platform branding and audience for the project. For an external project in Testing, add your Google account under **Audience → Test users**. Configure the YouTube read-only scope under Data Access if required.
3. In [Clients](https://console.cloud.google.com/auth/clients), create an OAuth client of type **Desktop app**. Download its JSON file and keep it private.
4. In Echofern, go to **YT Sync → Google client setup → Choose JSON and sign in**, choose that JSON file and complete Google sign-in in your default browser. Select the channel that owns your playlists. The callback uses a temporary port on 127.0.0.1. Keep Echofern open.
5. Press **Sync** next to a playlist, then **Done**. Open the playlist by name in your regular library. Only songs with a playable Spotify match appear. The picker shows the number of unmatched entries. Press **Open** in the picker to review a saved playlist.

The picker uses Zenity or KDialog. To skip the picker for an installation without either utility, start Echofern with

```sh
ECHOFERN_GOOGLE_CLIENT="/path/to/client.json" echofern
```

**Auto-sync** is on by default. With Echofern open and signed in, the first check runs after about 30 seconds. Subsequent checks run every 15 minutes. Echofern refreshes the Spotify library and the current Spotify playlist or Liked Songs when no tracks are selected. For previously synced YouTube playlists it checks for changes, preserves order and duplicates, reuses matches and retries missing songs. For instance, a YouTube upload can appear after a matching track is released on Spotify. Releases outside these lists are outside the scope of sync. Closing the app stops polling.

In **YT Sync**, click the auto-sync row to pause or resume checks for this profile. **Refresh lists** discovers new playlists and removes local copies no longer returned by the channel. **Sync** updates an individual copy immediately. A failed refresh leaves its previous copy in place. **Remove copy** clears one local match list. Use **Reconnect** to renew authorization or switch Google accounts.

## What gets shared and stored

* Echofern requests [read-only YouTube access](https://developers.google.com/youtube/v3/docs/playlists/list) to list playlists owned by your channel and read their entries. Saved playlists owned by other people and special feeds may be absent. Quota limits or expired consent can interrupt sync.
* Echofern sends search terms derived from video titles and channel metadata to Spotify. It matches using track, artist and version information. Matches can be incorrect or unavailable. Deleted or private entries without usable metadata are skipped. The sync feature does not download YouTube audio or create or change cloud playlists on either service.
* Echofern uses its own Linux data directory, by default `~/.local/share/echofern` under the XDG data location. The `youtube` subdirectory contains one file per Spotify profile with the desktop client credentials, Google refresh token and local playlist data. Files have owner-only permissions and are **unencrypted**. Keep them out of shared backups.
* **Disconnect** asks for confirmation, then deletes the current profile's local YouTube data and token. To revoke Google access, also remove the app from [Google Account connections](https://myaccount.google.com/connections). Your original client JSON remains wherever you saved it.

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
