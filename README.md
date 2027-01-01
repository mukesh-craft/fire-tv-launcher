<!-- coderabbit-ai-generated:v1 -->

# Fire TV Launcher

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:1ac30c763e0ec3877846bfc2926a700920ecf193e5745a75dac5703dd85f7bcc -->

An Android TV launcher with an Apple TV-inspired interface. Kotlin discovers installed apps and handles device actions; Rust renders the interface with OpenGL ES 2.0.

## Launcher preview

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:133e930e8b1ef67a8daec2abe6f798eee2a2d238c3765a3684c85283839e6c34 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:bea10b6eac09fc0c80d0f3b9710e7c2aff2de50a1451fb344f627e363adc8927 -->

![Mockup of the Fire TV launcher with an artwork backdrop, six-app dock, and highlighted Cinema tile](docs/launcher-preview.svg)

This SVG mockup is drawn in code. Names and artwork are illustrative. On the device, the dock and grid show installed apps, and the focused app supplies the backdrop.

<!-- /coderabbit-ai-generated:v1 -->


<!-- /coderabbit-ai-generated:v1 -->

## Features

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:63fdc83bb12faafef074f1297f2e4afe67b9106c2a66d821bb0a1b941b211006 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:b2eb07dea723cbe69589cf4fc5c46aa7614414f6e302ce2e33da06e80b56f263 -->

- Browse and launch installed Android TV and Android apps with a remote.
- A six-app top row and a scrollable grid of the remaining visible apps.
- Hide the focused app and restore hidden apps from Control Center. Hidden apps are remembered across restarts.
- Control Center shortcuts for Wi-Fi, Do Not Disturb, audio and device settings, a browser, and power off. Available actions depend on the device.

<!-- /coderabbit-ai-generated:v1 -->

<!-- /coderabbit-ai-generated:v1 -->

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

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:0f57d4247a8d55c0dde6aff74de9f7a4d93c76dd13d37de55df63d1fa5ca7043 -->

The debug APK is generated at `build/outputs/apk/debug/fire-tv-launcher-debug.apk`. The repository uses a system Gradle installation and does not include a Gradle wrapper.

<!-- /coderabbit-ai-generated:v1 -->

## Install

Connect an authorized device with ADB, then install the debug APK:

```sh
adb devices
adb install -r build/outputs/apk/debug/fire-tv-launcher-debug.apk
```

Open **Fire TV Launcher** from the device's apps list. The app declares itself as a Home launcher, but choosing it as the default and handling the remote's Home button depend on the device and its software. An optional accessibility service requests Home key events when enabled; device restrictions can prevent it from receiving them.

## Remote controls

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:3a03fba94ac818689e40477f44560e083d7cfa0ee1ccec9a1c7ad3bb90192cf3 -->

- **Directional pad:** move between apps in the dock and grid. In Control Center, use up and down to select an action.
- **Select:** open the focused app or activate a Control Center action.
- **Menu**, **Settings**, or **Search:** open or close Control Center.
- **Back:** close Control Center, or move the launcher to the background.

<!-- /coderabbit-ai-generated:v1 -->

To hide an app, focus it, open Control Center, and choose **Hide Focused App**. Choose **Show Hidden Apps** to restore all hidden apps.

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:287b858a04a1ee8850b36d058d91ec17ee0c5af53e5d4784a5c1d61eb3df41b8 -->

## Settings

Open **Control Center → Settings** with the remote. Use Up and Down to find a category, Right or Select to enter its controls, Left to return to the categories, and Back to return to Control Center. The **Sound** shortcut opens the audio page directly.

- **Change here:** media volume and mute on supported audio outputs, Do Not Disturb where permitted, the Home clock format, and hidden app restoration.
- **Open device settings:** network, display and audio, applications, Bluetooth and remotes, equipment, live TV, Amazon accounts and profiles, preferences, notifications, accessibility, and device maintenance. These shortcuts open the matching system page where available, or the main settings screen with a hint. **Fire TV Settings** opens the full system menu for any option your device provides.

Do Not Disturb requires Android 6.0 or later and notification policy access. TVs and receivers may control their own volume. Fire OS handles account changes, parental controls, HDMI-CEC, updates, restart, and reset. Available system pages and controls vary by model and Fire OS version.

<!-- /coderabbit-ai-generated:v1 -->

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
