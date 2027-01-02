<!-- coderabbit-ai-generated:v1 -->

# Native liquid glass on Fire TV

[Apple’s introduction to Liquid Glass](https://www.apple.com/newsroom/2025/06/apple-introduces-a-delightful-and-elegant-new-software-design/) describes a dynamic material that reflects and refracts its surroundings. [Apple’s materials guidance](https://developer.apple.com/design/human-interface-guidelines/materials) distinguishes clear and denser material treatments and explains why legibility and reduced transparency matter. Translucency, a tint, and a blur can suggest frosted glass. A lens also **moves the apparent position of details behind it**. Its curvature and rim lighting change the look at the edge, and the material changes with focus and motion.

This is a native implementation for the launcher. The [Liquid Glass UI web kit](https://liquidglass.onemorethink.dev) requires a React and WebGL2 app. The launcher draws in Rust and OpenGL ES 2.0 and uses Android for the surface, input, and system integrations.

## Where it appears

- **Control Center:** one refractive panel above the home scene, with a distinct tab track, readable action cards, and edge lighting that follows remote focus. Moving the panel changes which underlying details the glass bends. The surrounding scene dims while icons and text stay sharp.
- **Dock, navigation, and clock:** these sample the existing wallpaper directly. They share the curved-edge material and do not need another scene buffer.
- **Reduced transparency:** the launcher uses solid surfaces and skips the capture pass. If a driver cannot supply a usable framebuffer, the panel still refracts the fixed wallpaper or the launcher’s gradient.

## Cost on older devices

The shader derives its surface normal from the rounded outline and uses it to displace one sample from the backdrop. The same computation produces the grazing light at the rim. There is no per-control blur or extra texture.

Control Center lazily allocates one 480×270 RGB565 texture (259,200 bytes of pixel payload before driver overhead). The capture draws only the launcher underlay and reuses the screen’s vertex upload. When only the panel, its selected action, or its edge light changes, the capture is reused. A changed underlay or texture upload invalidates it; EGL context recreation drops it. The clock uses the existing periodic update and there is no idle glass animation.

## Device verification

Open Control Center over the Apps drawer, with some tiles behind its lower corners. Check that the edges bend the wallpaper and tiles and that the brighter edge follows the selected action. Repeat in Home, in each tab, after returning from an app, and with reduced transparency. Use the [device checklist](fire-tv-verification.md) to record frame pacing and memory at 720p and 1080p. Host GLES testing verifies the drawing paths but cannot establish frame time or memory use on the original Fire TV Stick.
