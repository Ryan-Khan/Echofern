#!/usr/bin/env bash
# Android SDK 35 and JDK 17 or 21. Gradle 8.11.1 resolves AndroidX and Google Play services.
set -euo pipefail
cd "$(dirname "$0")/.."
sdk=${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK}
tools=${BUILD_TOOLS:-"$sdk/build-tools/35.0.0"}
out="$PWD/dist"
temp="$PWD/android/build/pack"
mkdir -p "$out" "$temp"/{res/drawable-nodpi,assets}
cp assets/logo-256.png "$temp/res/drawable-nodpi/echofern.png"
cp assets/fonts/Monocraft.otf assets/fonts/Monocraft-Bold.otf assets/fonts/SpotifyMixUI-Regular.ttf assets/fonts/SpotifyMixUI-Bold.ttf licenses/Monocraft-OFL.txt LICENSE "$temp/assets/"
cp assets/icons/PNG/{Heart,Music,Folder,Play,Pause,SkipForward,SkipBack,Search,Star,Clock,Wave,Home,Trash,Plus,Shuffle,Repeat,Library,Grid,Sliders,Mic,Pin,Queue,MusicQueue,Volume,VolumeX,Devices,Download,Gear,Echofern,User,Desktop,Photo,Bell,Copy,Sidebar}.png "$temp/assets/"
gradle -p android assembleRelease
apk=android/build/outputs/apk/release/android-release-unsigned.apk
[[ -f "$apk" ]] || apk=android/build/outputs/apk/release/Echofern-release-unsigned.apk
if [[ -z "${ECHOFERN_KEYSTORE:-}" ]]; then
    ECHOFERN_KEYSTORE="$temp/preview.p12"
    export ECHOFERN_STORE_PASS=preview-only
    [[ -e "$ECHOFERN_KEYSTORE" ]] || keytool -genkeypair -keystore "$ECHOFERN_KEYSTORE" -alias echofern -storepass:env ECHOFERN_STORE_PASS -dname "CN=Echofern Preview" -keyalg RSA -keysize 2048 -validity 365
    name=Echofern-preview
else
    ver=$(sed -n "s/.*versionName '\([^']*\)'.*/\1/p" android/build.gradle | head -1)
    name="Echofern-${ver}-Android"
fi
"$tools/apksigner" sign --ks "$ECHOFERN_KEYSTORE" --ks-pass env:ECHOFERN_STORE_PASS --out "$out/$name.apk" "$apk"
"$tools/apksigner" verify --verbose --print-certs "$out/$name.apk"
"$tools/zipalign" -c 4 "$out/$name.apk"
