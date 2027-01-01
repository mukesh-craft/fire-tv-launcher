<!-- coderabbit-ai-generated:v1 -->

# Fire TV Launcher

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:1ac30c763e0ec3877846bfc2926a700920ecf193e5745a75dac5703dd85f7bcc -->

An Android TV launcher with an Apple TV-inspired interface. Kotlin discovers installed apps and handles device actions; Rust renders the interface with OpenGL ES 2.0.

## Launcher preview

![Mockup of the Fire TV launcher with an artwork backdrop, favorites shelf, app dock, and highlighted Cinema tile](docs/launcher-preview.svg)

This SVG mockup is drawn in code. The names and artwork are illustrative. On the device, the shelves show installed apps, and the focused app supplies the backdrop.


<!-- /coderabbit-ai-generated:v1 -->

## Features

- Browse and launch installed Android TV and Android apps with a remote.
- A favorites shelf showing the first eight visible apps, plus a dock of all visible apps.
- Hide the focused app and restore hidden apps from Control Center. Hidden apps are remembered across restarts.
- Control Center shortcuts for Wi-Fi, Do Not Disturb, audio and device settings, a browser, and power off. Available actions depend on the device.

## Requirements

- An Android or Fire TV device running Android 5.1 (API 22) or later, with OpenGL ES 2.0 and support for 32-bit ARM (`armeabi-v7a`) apps.
- JDK 17, Gradle 8.9, Rust with `rustup`, and `cargo-ndk`.
- Android SDK platform 34, build tools 34.0.0, platform tools, and NDK 25.2.9519653. Android SDK command-line tools provide `sdkmanager`.

## Build

Set `ANDROID_HOME` to your Android SDK directory and make `sdkmanager`, `cargo`, and `gradle` available on your `PATH`. From the repository root:

```sh
sdkmanager --sdk_root="$ANDROID_HOME" "platforms;android-34" "build-tools;34.0.0" "platform-tools" "ndk;25.2.9519653"
rustup target add armv7-linux-androideabi
cargo install cargo-ndk --locked
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/25.2.9519653"
./build_apk.sh
```

The debug APK is generated at `build/outputs/apk/debug/fire-tv-launcher-debug.apk`. The build script currently prints a different filename; check that directory for the generated APK. The repository uses a system Gradle installation and does not include a Gradle wrapper.

## Install

Connect an authorized device with ADB, then install the debug APK:

```sh
adb devices
adb install -r build/outputs/apk/debug/fire-tv-launcher-debug.apk
```

Open **Fire TV Launcher** from the device's apps list. The app declares itself as a Home launcher, but choosing it as the default and handling the remote's Home button depend on the device and its software. An optional accessibility service requests Home key events when enabled; device restrictions can prevent it from receiving them.

## Remote controls

- **Directional pad:** move between apps and shelves. In Control Center, use up and down to select an action.
- **Select:** open the focused app or activate a Control Center action.
- **Menu**, **Settings**, or **Search:** open or close Control Center.
- **Back:** close Control Center, or move the launcher to the background.

To hide an app, focus it, open Control Center, and choose **Hide Focused App**. Choose **Show Hidden Apps** to restore all hidden apps.

Do Not Disturb requires Android 6.0 or later and notification policy access. Power off and system settings shortcuts may be unavailable on some devices.

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:cc8c3854d470ef0c62fedaaa11a933ea796b8459d2a95c4b342a0beca1371e3e -->

## Performance on Fire TV

App artwork loads near the visible shelves and uses a bounded cache. The launcher redraws on demand for remote input, visible updates, and animations. Rust runs as a native library inside the Android app sandbox. Fire OS still schedules CPU time, manages memory, and handles display and remote input.

To check performance on a 1 GB Fire TV, compare memory at idle, after holding a direction on the remote, and after returning from a video app. With ADB connected, use `adb shell dumpsys meminfo com.example.firetvlauncher` for memory snapshots. Real-device testing is needed to measure frame pacing and remote response.

## Project layout

<!-- /coderabbit-ai-generated:v1 -->

- `android/src/` — Android activity, app discovery, and accessibility service.
- `src/` — Rust JNI bridge, UI state, font, and OpenGL renderer.
- `AndroidManifest.xml` and `res/` — Android configuration and resources.
- `.github/workflows/build-apk.yml` — APK build workflow.
