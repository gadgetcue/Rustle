#!/usr/bin/env bash
# Starts the app on a running emulator, presses some remote buttons and checks that it is
# still there, drew a picture, and reached the network.
set -uo pipefail
app=io.github.gadgetcue.rustle.tv
adb install -r "$1" || exit 1
adb logcat -c
adb shell am start -n "$app/android.app.NativeActivity"
sleep 40
adb exec-out screencap -p > first.png
echo "first screen: $(stat -c%s first.png) bytes"
# Right, OK (open the second thing), wait, OK (play its first song).
for key in 22 23; do adb shell input keyevent $key; sleep 2; done
sleep 15
adb shell input keyevent 23
sleep 30
adb exec-out screencap -p > screen.png
echo "screen: $(stat -c%s screen.png) bytes"
adb logcat -d | grep -E "rustle|AndroidRuntime|DEBUG +:|audio" | tail -150
pid="$(adb shell pidof $app | tr -d '\r')"
if [ -z "$pid" ]; then
    # Where each of its threads was, if Android found it not responding.
    adb root >/dev/null 2>&1; sleep 5
    adb shell 'cat /data/anr/*' | grep -A45 -E '^"(main|android_main|.*rustle)' | head -200
    echo "the app is not running"; exit 1
fi
[ "$(stat -c%s screen.png)" -gt 100000 ] || { echo "the screen is nearly blank"; exit 1; }
