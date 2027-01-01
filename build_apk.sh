#!/bin/bash
# Build the Fire TV launcher APK (armv7) from Rust cdylib + Gradle.
set -e

# 1. Build Rust cdylib for armv7
cargo ndk -t armv7-linux-androideabi -o . build --release

# 2. Copy the .so into the expected jniLibs location
SO=$(find target/armv7-linux-androideabi/release -name "*.so" | head -1)
if [ -n "$SO" ]; then
  mkdir -p android/src/main/jniLibs/arm
  cp "$SO" android/src/main/jniLibs/arm/
fi

# 3. Build the Android APK
./gradlew assembleRelease

echo "APK built at fire-tv-launcher/app/build/outputs/apk/release/app-release.apk"
