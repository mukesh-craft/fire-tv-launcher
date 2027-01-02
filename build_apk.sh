#!/bin/bash
set -euo pipefail
cargo ndk -t arm64-v8a -t armeabi-v7a -o android/src/main/jniLibs build --release --locked
gradle assembleDebug --stacktrace
echo "APK: build/outputs/apk/debug/fire-tv-launcher-debug.apk"
