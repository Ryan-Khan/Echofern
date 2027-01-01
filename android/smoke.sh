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
