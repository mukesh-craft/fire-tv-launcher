<!-- coderabbit-ai-generated:v1 -->

# Fire TV verification

Compare the original branch commit `28fa2cc8e43d4299ac202b4c4bf1e468f6a803de` with the candidate on the same Fire TV. Use the same firmware, resolution, refresh rate, installed apps, network, accessibility settings and workload. Retain the baseline APK. Both builds use the same package name, so install one at a time using APKs signed with the same key. Start each run with the same launcher preferences and do not use a factory reset.

## Device checks

- Record the model, Fire OS version and the output of `adb shell getprop ro.product.cpu.abilist`. Check a 32-bit Fire OS device and a 64-bit Fire OS device where available. Confirm both can open Home and Settings.
- At the resolutions the TV offers, check dock alignment, image proportions, Control Center and focus during fast scrolling. Return from Settings, another app, and standby. The native renderer should recreate textures if the EGL context was lost.
- Open a Fire TV app from Home and from the list fallback if triggered. Install, update and remove a test app while browsing. Verify the list, focus and thumbnails update. Hide an app, restart the launcher, and restore it.
- Test D-pad, Select, Home, Back and Menu with the remote. Home behavior depends on firmware and accessibility settings. Check DND with and without policy access, and confirm the displayed state matches system settings. Check supported and fixed-volume audio routes.

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:32129cd819da17f7370c03625f78c82f7665a68182ed705c04670a5c077c461a -->

## Library and remote checks

1. Use Menu → Select. Pin two apps and move one to the first position. Rename it, choose a category, launch it, and check Library → Recently opened. Search for its alias and package. Check empty results and Back.
2. Hide the selected app, check the next selection and search exclusion, then restore just that package. Restart the process and reboot the device. Check all changes, including the original hidden list on upgrade.
3. On a device with a picker, import a wide and a tall image, cancel an import, interrupt a replacement and try an unreadable file. Confirm the previous tile survives failure and reset returns the package artwork. Test updates, uninstall and reinstall while the list is open.
4. With and without a picker or App Info handler, check the available actions. Verify text entry and Back with the Fire TV keyboard, and check the panel at 720p and 1080p.

## Before and after measurements

<!-- /coderabbit-ai-generated:v1 -->

1. Run the same scenarios on each build: 30 seconds settled on Home, 30 seconds scrolling the grid, return from the same video app, then repeat after standby. Use `scripts/profile-fire-tv.sh before-idle 30 1` and equivalent labels for each scenario and build. It saves `dumpsys meminfo --package` and `dumpsys cpuinfo` samples. Compare median and highest sampled total PSS across the launcher processes, plus Java/native heap and graphics/mtrack values when reported. Memtrack is device-dependent and does not necessarily equal texture residency.
2. For cold startup, run `adb shell am start -W -S -n com.example.firetvlauncher/.GLSurfaceViewActivity` five times per build, recording the reported times. This stops and relaunches the app. Also record time to the first usable Home with artwork, since activity launch timing does not capture all asynchronous work.
3. For GL frame timing, find the launcher's SurfaceView layer with `adb shell dumpsys SurfaceFlinger --list`. Pass that exact name as the fourth script argument if the Fire OS build exposes `--latency`. Use elapsed times between distinct, valid presentation timestamps; exclude zero or pending entries and deduplicate overlapping samples. Report median, p95 and missed refresh periods **during animation**, separately from the on-demand idle gaps. If the device does not expose the layer timing, collect a system trace where supported and report the gap instead of substituting Android View frame statistics for the GLES surface.
<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:6993797195725bc0a4ed25db6e313ba258d0998cb1662725b453957aa73c6b16 -->

4. Where available, compare GPU driver memory with a trace or graphics counters. The cache budget includes icon RGBA and title alpha payloads. It excludes the fixed UI font, driver overhead and other process memory.

<!-- /coderabbit-ai-generated:v1 -->

## Current evidence

Local unit tests, the Android lint and dual-ABI APK build, and a host JNI/software OpenGL check are separate from the device checks above. No physical device was available for before/after profiling, remote input, Fire OS settings permissions, or runtime validation. No hardware performance figures are reported.
