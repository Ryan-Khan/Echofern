# Echofern for Android

Install the [signed Android 0.11.6 APK](https://github.com/Ryan-Khan/Echofern/releases/download/android-v0.11.7/Echofern-0.11.7-Android.apk) over the signed 0.11.5 APK. Keep the existing installation to retain local playlists. Android 8 or newer is required.

## Listening

Open **Library → Spotify Sync**. Use your Spotify app's client ID with the redirect URI `echofern://callback`. Register that URI in the [Spotify dashboard](https://developer.spotify.com/dashboard). Existing users should choose **Reconnect** once to grant playback permissions. Echofern uses PKCE and never needs a Spotify client secret.

Tap a catalog result or matched playlist song. Echofern prefers a matching local file. For Spotify songs it tries the [Web Playback SDK](https://developer.spotify.com/documentation/web-playback-sdk) in Android System WebView. This is experimental. Full tracks need Premium, access to the Spotify client, and compatible protected-media support. Spotify documents Android browsers, and WebView support varies by device. If the player cannot start, choose **Use Connect** to control an active Spotify device or **Open Spotify**. Start a song on that device first. Spotify Connect plays audio on the selected device. Keep Echofern open for the embedded player.

Local audio works without either account. Use **Library → Import Audio Files**.

## Importing YouTube

**Google authorization requires the publisher registration below.** Until registration is complete, paste song titles or use a public playlist link with a YouTube Data API key.

1. Open **Library → YT Sync → Connect Google** and allow read-only YouTube access in Google Play services.
2. Echofern checks the playlists you own and liked videos. The API's [owned playlist filter](https://developers.google.com/youtube/v3/docs/playlists/list) excludes playlists saved from other channels. Paste their playlist links into YT Sync to include them.
3. Open a matched list in **Library**. **Refresh** rechecks its source and merges new songs without repeating existing matches. A paste of plain text rechecks those titles only. Auto-sync checks every 15 minutes while the app is open. Turn it off in YT Sync.

The importer filters playlist videos to YouTube's Music category. Misclassified songs, unavailable videos and private videos without access may be missing. Local matching runs first. When connected, Spotify receives search terms for unresolved songs. The first playable result can be a different recording. The app writes matches to its own storage and leaves the source playlists unchanged.

Disconnecting Google stops account sync and keeps local copies. To revoke Google access, use [Google account connections](https://myaccount.google.com/connections).

## Publisher setup for Google

Only the publisher needs these steps. No JSON file or OAuth secret is distributed to listeners.

1. Create or select the Echofern project in [Google Cloud](https://console.cloud.google.com/projectcreate). Enable [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com).
2. Configure [Google Auth Platform](https://console.cloud.google.com/auth/overview) with the app's name, support contact and audience. Add the read-only scope `https://www.googleapis.com/auth/youtube.readonly`. While testing, add each tester's Google email under Audience.
3. Create an [Android OAuth client](https://console.cloud.google.com/auth/clients/create?type=ANDROID) using the [Android package and release fingerprint](https://developer.android.com/identity/authorization) below.

| Field | Value |
| --- | --- |
| Package | `io.github.ryankhan.echofern` |
| SHA-1 | `59:D5:92:9C:1B:8B:88:FD:AA:D4:98:2D:77:E6:1F:2B:A6:9B:13:5F` |

4. Test with the signed APK on a phone with Google Play services. Confirm that a private playlist imports and that a second refresh adds no duplicates. Complete Google's publishing and verification requirements before offering access to everyone. Locally signed previews require their own certificate registration.

## Updates

Open **Library → App updates** to check now or turn off the automatic six-hour checks. Version 0.11.5 needs one manual upgrade. Starting with 0.11.6 Echofern offers newer stable APKs from this project's GitHub releases. On unmetered networks, automatic checks download the update in advance. On metered networks or after a manual check, tap **Download**. Echofern verifies the size, SHA-256 digest, application ID, version and signing certificate. Android may ask you to allow this source and confirm installation. Declining leaves the installed app in place. Source commits alone do not trigger an update.

## Building a preview

Use JDK 21, Gradle 8.11.1, Android SDK platform 35 and Build Tools 35.0.0. Set `ANDROID_HOME`. From the repository root run the following.

```sh
bash android/build.sh
gradle -p android testReleaseUnitTest
# With an Android emulator connected
bash android/smoke.sh
```

The preview uses a local test certificate. Release builds use `ECHOFERN_KEYSTORE` and `ECHOFERN_STORE_PASS` supplied privately. Never publish a keystore or password.
