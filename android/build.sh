#!/usr/bin/env bash
# Android SDK 35 and JDK 17 or 21. No Gradle, network or third-party runtime dependencies.
set -euo pipefail
cd "$(dirname "$0")/.."
sdk=${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK}
tools=${BUILD_TOOLS:-"$sdk/build-tools/35.0.0"}
api=${ANDROID_JAR:-"$sdk/platforms/android-35/android.jar"}
out="$PWD/dist"
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
mkdir -p "$out" "$temp"/{classes,dex,res/drawable-nodpi,assets}
cp assets/logo-256.png "$temp/res/drawable-nodpi/echofern.png"
cp assets/fonts/Monocraft.otf assets/fonts/Monocraft-Bold.otf assets/fonts/SpotifyMixUI-Regular.ttf assets/fonts/SpotifyMixUI-Bold.ttf licenses/Monocraft-OFL.txt LICENSE "$temp/assets/"
cp assets/icons/PNG/{Heart,Music,Folder,Play,Pause,SkipForward,SkipBack,Search,Star,Clock,Wave,Home,Trash,Plus,Shuffle,Repeat,Library,Grid,Sliders,Mic,Pin,Queue,MusicQueue,Volume,Devices,Download,Gear,Echofern}.png "$temp/assets/"
"$tools/aapt2" compile --dir "$temp/res" -o "$temp/res.zip"
"$tools/aapt2" link -I "$api" -A "$temp/assets" --manifest android/AndroidManifest.xml -o "$temp/app.apk" "$temp/res.zip"
javac -encoding UTF-8 --release 11 -cp "$api" -d "$temp/classes" android/src/*.java
jar cf "$temp/app.jar" -C "$temp/classes" .
"$tools/d8" --release --min-api 26 --lib "$api" --output "$temp/dex" "$temp/app.jar"
(cd "$temp/dex" && zip -q "$temp/app.apk" classes*.dex)
"$tools/zipalign" -p -f 4 "$temp/app.apk" "$temp/aligned.apk"
if [[ -z "${ECHOFERN_KEYSTORE:-}" ]]; then
    ECHOFERN_KEYSTORE="$temp/preview.p12"
    export ECHOFERN_STORE_PASS=preview-only
    keytool -genkeypair -keystore "$ECHOFERN_KEYSTORE" -alias echofern -storepass:env ECHOFERN_STORE_PASS -dname "CN=Echofern Preview" -keyalg RSA -keysize 2048 -validity 365
    name=Echofern-preview
else
    name=Echofern-0.11.5-Android
fi
"$tools/apksigner" sign --ks "$ECHOFERN_KEYSTORE" --ks-pass env:ECHOFERN_STORE_PASS --out "$out/$name.apk" "$temp/aligned.apk"
"$tools/apksigner" verify --verbose --print-certs "$out/$name.apk"
"$tools/zipalign" -c 4 "$out/$name.apk"
