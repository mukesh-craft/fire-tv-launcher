#!/bin/bash
set -euo pipefail
cargo ndk -t armeabi-v7a -o android/src/main/jniLibs build --release
gradle assembleDebug --stacktrace
echo "APK: build/outputs/apk/debug/fire-tv-launcher-debug.apk"
