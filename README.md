<!-- coderabbit-ai-generated:v1 -->

# Fire TV Launcher

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:1ac30c763e0ec3877846bfc2926a700920ecf193e5745a75dac5703dd85f7bcc -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:b5d84ecff6d864bee7c924cae355214b40ff28378e010466b83ec64bf0ac935d -->

An Amazon Fire TV launcher with an Apple TV-inspired interface. Kotlin discovers installed apps and handles Fire OS actions; Rust renders the interface with OpenGL ES 2.0.

<!-- /coderabbit-ai-generated:v1 -->

## Launcher preview

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:133e930e8b1ef67a8daec2abe6f798eee2a2d238c3765a3684c85283839e6c34 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:bea10b6eac09fc0c80d0f3b9710e7c2aff2de50a1451fb344f627e363adc8927 -->

![Mockup of the Fire TV launcher with an artwork backdrop, six-app dock, and highlighted Cinema tile](docs/launcher-preview.svg)

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:991a29bc7493b154e8e97320fcfa639aecc13f621d0bb1d1576fde9d04b1f12e -->

The SVG illustrates the earlier layout. Home now pairs a focused title and artwork with a blue-green gradient, mint selection ring and six-column grid. The launcher uses installed banners or icons and shapes text with the Fire OS font.

<!-- /coderabbit-ai-generated:v1 -->

<!-- /coderabbit-ai-generated:v1 -->


<!-- /coderabbit-ai-generated:v1 -->

## Features

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:63fdc83bb12faafef074f1297f2e4afe67b9106c2a66d821bb0a1b941b211006 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:b2eb07dea723cbe69589cf4fc5c46aa7614414f6e302ce2e33da06e80b56f263 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:6b169922abc6d2e0cde824bac48db04e20aee744b94165e936a959bbfb8cb979 -->

- Browse and launch installed Fire TV apps with the remote.

<!-- /coderabbit-ai-generated:v1 -->
- A six-app top row and a scrollable grid of the remaining visible apps.
- Hide the focused app and restore hidden apps from Control Center. Hidden apps are remembered across restarts.
- Control Center shortcuts for Wi-Fi, Do Not Disturb, audio and device settings, a browser, and power off. Available actions depend on the device.

<!-- /coderabbit-ai-generated:v1 -->

<!-- /coderabbit-ai-generated:v1 -->

## Requirements

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:cba96945fabff8dd2e87fecb596d69925851585feb790fb6ab1cc7e72ac3b8c0 -->

- A Fire TV running Fire OS (Android API 22 or later) with OpenGL ES 2.0. The APK contains `arm64-v8a` for 64-bit Fire OS models and `armeabi-v7a` for existing 32-bit Fire TV targets. Fire OS selects the binary it supports; a 64-bit processor alone does not guarantee 64-bit app support. See [Amazon’s device specifications](https://developer.amazon.com/docs/device-specs/device-specifications-fire-tv-streaming-media-player.html).

<!-- /coderabbit-ai-generated:v1 -->
- JDK 17, Gradle 8.9, Rust with `rustup`, and `cargo-ndk`.
- Android SDK platform 34, build tools 34.0.0, platform tools, and NDK 25.2.9519653. Android SDK command-line tools provide `sdkmanager`.

## Build

Set `ANDROID_HOME` to your Android SDK directory and make `sdkmanager`, `cargo`, and `gradle` available on your `PATH`. From the repository root:

```sh
sdkmanager --sdk_root="$ANDROID_HOME" "platforms;android-34" "build-tools;34.0.0" "platform-tools" "ndk;25.2.9519653"
<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:d34439d1d35869e87f21da56a6e8cc26c4e5a4d377e4feb2b78ef0e8acb19789 -->

rustup target add aarch64-linux-android armv7-linux-androideabi
cargo install cargo-ndk --version 4.1.2 --locked

<!-- /coderabbit-ai-generated:v1 -->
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
<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:c2b1e983685875d939bd3b2ae3dbec8e8eff93b41c50ff3a476916d08d75e891 -->

- **Menu** or **Settings:** open or close Control Center. **Menu → Select** opens App Options for the focused app.
- **Search:** find apps by name or package when Fire OS forwards the key. **Menu → Search Apps** works with a standard D-pad.

<!-- /coderabbit-ai-generated:v1 -->
- **Back:** close Control Center, or move the launcher to the background.

<!-- /coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:c0374ed52aa4a679d970329cc20a0e0acc16a04a0cc4fa65b793f0c3f6ff9967 -->

## Organize apps

- **App Options:** Launch, pin or unpin, move within the pinned or unpinned group, rename, set a category or hide. To move, choose the destination number. To clear a name or category, erase the text, then select Save. Pinned apps appear before other apps. Only the first six fit in the dock.
- **Library:** browse all visible apps, pinned apps, categories or up to 12 recently opened apps. Selecting a result opens its options. Recent means this launcher successfully handed a launch request to Fire OS.
- **Restore a hidden app** in Library restores one app. **Show Hidden Apps** in Control Center restores all. Hidden apps stay out of search, recents and categories.
- **App info** and **Choose artwork** require a compatible Fire OS handler. Choose an image with the system picker. The launcher stores a fitted 256×144 PNG in private storage, independent of the original. **Reset artwork** restores the installed artwork. No broad storage permission is required.
- **Back** dismisses a library sheet. For text entry use the system keyboard, then move down to Save or a search result.

The existing private launcher preferences retain the clock and hidden set. A versioned JSON snapshot stores pin membership, order, names, categories and recents alongside the previous snapshot for recovery. Existing installations start with their original hidden list and default alphabetical order. Invalid snapshots fall back to the previous valid snapshot or defaults. Artwork uses Android AtomicFile separately. Unavailable packages disappear from the catalog; their customizations remain for reinstallation. Clearing the launcher's data erases these preferences and images.

<!-- /coderabbit-ai-generated:v1 -->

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

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:41a18e94ed4411516e37c90149b785cb67beee90efc0df108507b98ddd369270 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:46ddc04e52d6bbb980658f3dd5a98f0626adc01115e94a35a127e558aa26d1e1 -->

The cache counts RGBA icons and single-channel title masks. It admits up to 10 MiB by default, capped at 6 MiB on low-RAM devices. Under pressure it targets 3 MiB and releases the least recently used offscreen textures first. Visible and focused textures stay pinned; new uploads pause if those alone exceed the budget. The fixed UI font, staging buffers, runtime heap and driver overhead are separate.

<!-- /coderabbit-ai-generated:v1 -->

For a custom build, pass `-PfireTvArtworkBudgetKiB=8192` and/or `-PfireTvTrimArtworkBudgetKiB=3072` to Gradle. The application redraws on demand for remote input, animations, visible updates, and surface changes.

See [profiling and device checks](docs/fire-tv-verification.md) for a repeatable Fire TV comparison. No Fire TV was available for baseline or after-change measurements in the development sandbox.

<!-- /coderabbit-ai-generated:v1 -->

## Project layout

<!-- /coderabbit-ai-generated:v1 -->

- `android/src/` — Android activity, app discovery, and accessibility service.
- `src/` — Rust JNI bridge, UI state, font, and OpenGL renderer.
- `AndroidManifest.xml` and `res/` — Android configuration and resources.
- `.github/workflows/build-apk.yml` — APK build workflow.
