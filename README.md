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

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:0fca6e9d5d6098796a46ef1e5c05ff54cb2798b3a79553a71b57eefce7f0cc7a -->

- **Directional pad:** move through the six favorites and Apps grid. Up from Favorites opens the navigation bar; Left and Right move between Home, Apps, Library, Search, and the separate clock and Settings button. Down returns to the current app row.
- **Select:** open the focused app, destination, or Control Center action.

<!-- /coderabbit-ai-generated:v1 -->
<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:c2b1e983685875d939bd3b2ae3dbec8e8eff93b41c50ff3a476916d08d75e891 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:31b7a552c415f8ee2b001c490480cf29291c7b42d3ca8899ca85b1378e1d9273 -->

- **Menu** or **Settings:** open or close Control Center. Up moves from the first row of actions to the categories, Left and Right choose a category, and Down enters its actions. App Options is in **App actions**.
- **Search:** use the navigation bar, the App actions category, or the Search key on remotes that forward it.

<!-- /coderabbit-ai-generated:v1 -->

<!-- /coderabbit-ai-generated:v1 -->
<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:dbb19d8b500a2f3834107deafbdcf4a1e4ffb82226d24a4c30374330bac781e5 -->

- **Back:** in Control Center, return to the categories, then close it to restore focus. From the app rows, Back moves the launcher to the background.

<!-- /coderabbit-ai-generated:v1 -->

<!-- /coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:c0374ed52aa4a679d970329cc20a0e0acc16a04a0cc4fa65b793f0c3f6ff9967 -->

## Organize apps

- **App Options:** Launch, pin or unpin, move within the pinned or unpinned group, rename, set a category or hide. To move, choose the destination number. To clear a name or category, erase the text, then select Save. Pinned apps appear before other apps. Only the first six fit in the dock.
- **Library:** browse all visible apps, pinned apps, categories or up to 12 recently opened apps. Selecting a result opens its options. Recent means this launcher successfully handed a launch request to Fire OS.
- **Restore a hidden app** in Library restores one app. **Show Hidden Apps** in Control Center restores all. Hidden apps stay out of search, recents and categories.
<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:649c596e70206b5e2b88803f7d3488c5f03cf83e3ee5865367e56b5d9b52c50f -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:14331c59d83a9c73f57dc051b519282a1a1bb5ca84cc969d6d1442b57d9173b0 -->

- **App info** and **Choose artwork** require a compatible Fire OS handler. The picker stores a fitted PNG in private storage. **Reset artwork** restores the installed artwork. The picker does not use broad storage permission.

<!-- /coderabbit-ai-generated:v1 -->
- **Back** from an app's options in Library or Search restores that list and selection. Use the system keyboard for text entry, then move down to Save or a search result.

<!-- /coderabbit-ai-generated:v1 -->

The existing private launcher preferences retain the clock and hidden set. A versioned JSON snapshot stores pin membership, order, names, categories and recents alongside the previous snapshot for recovery. Existing installations start with their original hidden list and default alphabetical order. Invalid snapshots fall back to the previous valid snapshot or defaults. Artwork uses Android AtomicFile separately. Unavailable packages disappear from the catalog; their customizations remain for reinstallation. Clearing the launcher's data erases these preferences and images.

<!-- /coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:287b858a04a1ee8850b36d058d91ec17ee0c5af53e5d4784a5c1d61eb3df41b8 -->

## Settings

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:736326e19e18736dd52a9bab66942ecdb5f1545ac684eec4fbc5981367dcf7ce -->

Open **Control Center → Launcher → Settings** or select the clock and Settings button in the navigation bar. Use Up and Down to find a category, Right or Select to enter its controls, and Left to return to the categories. The **Sound** shortcut opens the audio page directly.

- **Change here:** media volume and mute on supported audio outputs, Do Not Disturb where permitted, the Home clock format, reduced transparency, and hidden app restoration.

<!-- /coderabbit-ai-generated:v1 -->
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

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:c482a22940facc6ff1909000c1c89ff82a6579e6b095a642d3bac50066e93934 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:764debdee557120c86c192ba75a9736832118031bc2d65a5cc174662c405e6db -->

For a custom build, pass `-PfireTvArtworkBudgetKiB=8192` and/or `-PfireTvTrimArtworkBudgetKiB=3072` to Gradle. The bundled lake photo stays fixed while focus and panels move over it. The launcher uses one RGB565 backdrop (1280×720 on compact devices or HD output, 1920×1080 otherwise). It releases the CPU upload buffer after upload and keeps the app tile cache separate. An existing local `Pictures/Glass/background.jpg` can override the bundled backdrop. No network artwork or new permissions are needed.

<!-- /coderabbit-ai-generated:v1 -->

<!-- /coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:f1ad5842e389179c895ea8377043bcef686e91bf5e0dd1fa524c7e2252bfa6e3 -->

See [how the native liquid glass works](docs/liquid-glass.md) for the optical effect, texture budget, and checks. Use the [profiling and device checklist](docs/fire-tv-verification.md) to compare builds on your Fire TV. No Fire TV was available for device measurements in the development sandbox.

<!-- /coderabbit-ai-generated:v1 -->

<!-- /coderabbit-ai-generated:v1 -->

## Project layout

<!-- /coderabbit-ai-generated:v1 -->

- `android/src/` — Android activity, app discovery, and accessibility service.
- `src/` — Rust JNI bridge, UI state, font, and OpenGL renderer.
- `AndroidManifest.xml` and `res/` — Android configuration and resources.
- `.github/workflows/build-apk.yml` — APK build workflow.
