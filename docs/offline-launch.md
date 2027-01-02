<!-- coderabbit-ai-generated:v1 -->

# Fire TV: offline handoff and optional DNS filtering

Home launches the selected component directly. If it changed, Fire OS gets a chance to resolve it again. On pause, Home drops pending artwork and references to decoder buffers. Fire OS controls reclamation. The launcher does not issue shell commands, stop other apps, clear their caches, or run a network service. The APK permission check allows only audio settings and notification policy access.

## After installation

Turn off ADB Debugging in Developer Options after sideloading. [Amazon's instructions](https://developer.amazon.com/docs/fire-tv/connecting-adb-to-device.html) describe network access to the TV. A loopback address in a client would not restrict other clients. Keep port 5555 off the public Internet. Use a privately signed release for deployment; test keys are not production keys.

## Optional filtering outside the TV

1. Record the current router DNS and DHCP settings. Use a trusted LAN resolver such as [Pi-hole](https://docs.pi-hole.net/main/post-install/) with a stable LAN address. Restrict its DNS and admin access to trusted clients.
2. Reserve the TV's address. If the router supports per-device DNS, assign the resolver to the TV only. Include IPv6 DNS where applicable. If this is unavailable, use a separate TV network or leave DNS unchanged to avoid affecting other devices.
3. Renew the TV's lease by reconnecting Wi-Fi. Confirm TV queries reach the resolver, then enable a conservative tracker list. Check sign-in, catalog images, playback, purchases and updates. Allow individual required domains if necessary. Minimize query retention.
4. To recover from outages or playback failures, restore the previous DNS settings and reconnect the TV.

DNS rules cannot filter individual URLs, distinguish same-domain ads, or cover apps using independent resolvers. An encrypted upstream protects only that resolver connection. It does not upgrade Fire OS or other apps' TLS.

## Measuring a change

Compare the same TV, app version, network and account. Time Select to first usable video for cold starts and warm returns separately. Repeat each at least ten times per build, alternating builds, with DNS unchanged. Record median and slowest runs. Then repeat with filtering alone. Keep content caches intact. See [hardware verification](fire-tv-verification.md) for memory profiling.
