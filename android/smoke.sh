#!/usr/bin/env bash
set -euo pipefail
mkdir -p phone
trap 'adb logcat -d -s AndroidRuntime:E | tail -n30' EXIT
app=io.github.ryankhan.echofern
adb install -r dist/Echofern-preview.apk
adb shell am start -W -n "$app/.Home"
sleep 3
for theme in "Studio 95" "Pine Bay" "Sunset FM"; do
  adb shell pidof "$app"
  adb shell uiautomator dump /sdcard/view.xml
  adb pull /sdcard/view.xml phone/view.xml
  adb exec-out screencap -p > "phone/${theme// /-}.png"
  read -r x y < <(python3 - "$theme" <<'PY'
import re,sys,xml.etree.ElementTree as ET
root=ET.parse('phone/view.xml')
node=next(n for n in root.iter('node') if n.get('content-desc') == 'Change theme, '+sys.argv[1])
l,t,r,b=map(int,re.findall(r'\d+',node.get('bounds')))
assert l<r and t<b and node.get('clickable')=='true'
print((l+r)//2,(t+b)//2)
PY
)
  adb shell input tap "$x" "$y"
  sleep 1
done
# Also verify tapping Search and Library tabs and opening the Now Playing sheet
for tab in "Search" "Library" "Home"; do
  adb shell uiautomator dump /sdcard/view.xml
  adb pull /sdcard/view.xml phone/view.xml
  read -r x y < <(python3 - "$tab" <<'PY'
import re,sys,xml.etree.ElementTree as ET
root=ET.parse('phone/view.xml')
node=next(n for n in root.iter('node') if n.get('content-desc') == sys.argv[1])
l,t,r,b=map(int,re.findall(r'\d+',node.get('bounds')))
print((l+r)//2,(t+b)//2)
PY
)
  adb shell input tap "$x" "$y"
  sleep 1
  adb exec-out screencap -p > "phone/Tab-${tab}.png"
done
# Tap mini-player caption to open the full Now Playing sheet
adb shell uiautomator dump /sdcard/view.xml
adb pull /sdcard/view.xml phone/view.xml
read -r x y < <(python3 - <<'PY'
import re,xml.etree.ElementTree as ET
root=ET.parse('phone/view.xml')
node=next(n for n in root.iter('node') if n.get('text') == 'Tap to open player')
l,t,r,b=map(int,re.findall(r'\d+',node.get('bounds')))
print((l+r)//2,(t+b)//2)
PY
)
adb shell input tap "$x" "$y"
sleep 1
adb exec-out screencap -p > "phone/Now-Playing.png"
# Reach the account, playback and update controls without live accounts.
adb shell input keyevent KEYCODE_BACK
sleep 1
tap_label() {
    for step in 1 2 3; do
        adb shell uiautomator dump /sdcard/view.xml >/dev/null
        adb pull /sdcard/view.xml phone/view.xml >/dev/null
        if read -r x y < <(python3 - "$1" <<'PY'
import re,sys,xml.etree.ElementTree as ET
for n in ET.parse("phone/view.xml").iter("node"):
    if sys.argv[1] in (n.get("content-desc"),n.get("text")):
        x,y,r,b = map(int,re.findall(r'\d+', n.get("bounds")))
        if r>x and b>y+5:
            print((x+r)//2,(y+b)//2)
            break
PY
        ); then
            adb shell input tap "$x" "$y"
            sleep 1
            return
        fi
        adb shell input swipe 500 1550 500 720 350
    done
    return 1
}
tap_label Library
for item in "YT Sync" "Spotify Sync" "App updates"; do
    tap_label "$item"
    adb shell uiautomator dump /sdcard/view.xml >/dev/null
    adb pull /sdcard/view.xml phone/view.xml >/dev/null
    case "$item" in
        "YT Sync") grep -qi 'Connect Google' phone/view.xml ;;
        "Spotify Sync") grep -qi 'Premium' phone/view.xml ;;
        "App updates") grep -qi 'Check now' phone/view.xml ;;
    esac
    adb exec-out screencap -p > "phone/${item// /-}.png"
    adb shell input keyevent KEYCODE_BACK
    sleep 1
done
adb shell pidof "$app"
