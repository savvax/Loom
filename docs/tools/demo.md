# Loom Demo gallery

The example pages of [TelegramMessenger/Loom-demo](https://github.com/TelegramMessenger/Loom-demo) and how a host opens one. The catalog code lives in `Sources/LoomTools/Gallery/`; a host shows a page in the preview of its developer screen ([editor.md](editor.md)), normally in Debug builds only.

```swift
LoomDemoCatalog.shared.load { demos in
    if let page = demos.engine.first(where: { $0.id == "state" }) {
        preview.configure(LoomGallery.configuration(page, context: context, prelude: prelude, completion: LoomCompletionData()))
    }
}
```

## Pages

The demo pages ([TelegramMessenger/Loom-demo](https://github.com/TelegramMessenger/Loom-demo), loaded by `LoomDemoCatalog`) are a set of documents in sections with live examples of everything the engine does. Each section has a title, a one-line note and a working example. Pages:

- **Layout:** stacks, Grid, LazyGrid with grow/shrink reflow, List with sticky headers and swipe actions, horizontal ScrollView, Pager, Wrap, ViewThatFits.
- **Text:** fonts, spans and links, markdown, spoilers, custom emoji, Quote and CodeBlock, selection, the counter, TextField, SearchField, CodeField, RichInputRow.
- **Controls:** Button states, Toggle/Switch/Checkbox/Radio, Slider (plain, the `lineWidth:` knob slider, vertical), StepSlider, Segments, DatePicker, TimePicker, ColorPicker, `ui.menu`, `onMenu`, inline `Menu`, tooltips, keyboard focus.
- **Visuals:** shapes, Path and Svg, gradients (linear, radial, wallpaper, shimmer), shadows, animated blur, glass and glassGroup, backdrop blur and materials, particles, replicate and spoiler dust, shaders and MetalView, PieChart and Path/Rect charts.
- **Motion:** transitions (fade, pop, slide, bounce, grow|shrink), spring curves, a 3D flip, keyframes with restart and scrub, matchedGeometry, reveal and content transitions.
- **Media:** symbol and theme images, crossfade, content modes, Svg, Lottie, stickers, custom emoji, hosted video with `aboveNatives`.
- **Loom2D** and **Loom2D + native views:** a physics scene (drag, joints with a motor, collisions, shake, confetti), and bodies resting on a native text field and switch, drawn over or under them.
- **Loom3D** and **Loom3D + native views:** meshes, voxels, lights, shadows, PBR, spin and move, picking; and a `Panel3D` of real controls in the scene with a native field over it. A view hosts one Physics world and one Metal scene, so each combination is its own page.
- **Games**: six small original games with keyboard and mouse controls, a score and a restart, and the Message Finder; click the game first so it gets the keys. 2D: Shard Breaker (brick breaker, `p2d.body` keeps the comet's speed), Lantern Leap (platformer: `p2d.raycast` ground check, a kinematic mover, sensor lanterns), Comet Sweep (top-down shooter: spawned bodies, `bullet: true`, `p2d.burst` sparks). 3D: Grotto Tilt (tilt maze: `g3d.gravity`, sensor pits, follow camera), Slab Stacker (stacking with real 3D physics, `on collide3d` with the ground ends the round), Canyon Glide (fly-through: `on tick` flight, follow camera, streamed gates, `g3d.hit` spires).
- **Loom2D** capability pages: joints and motors (a motorised revolute rotor, a rope chain, a revolute bridge, a prismatic lift, a weld), picking and hit tests (`p2d.pointQuery` on click, a `p2d.raycast` laser on drag with the hit point and normal), and a stress page (up to 2400 bodies with an fps readout from `time.frame()`).
- **Loom3D** capability pages: lighting and shadows (sun azimuth and elevation, orbiting point lights, ambient and fog), materials (a PBR roughness × metalness grid, unlit vs lambert vs PBR), joints and motors (hinge motor, slider lift, ball-joint chain, spring, fixed), picking and hit tests (`on tap3d` pins, `g3d.raycast` normals, `g3d.hit` overlaps), camera controls (perspective, ortho and follow cameras built from state) and a stress page (up to 2000 rigid bodies or 10000 instanced spinning nodes, fps readout).
- **Native + 2D**: native sliders, switches, a text field and buttons drive gravity, wind, colour, a motor and the clock live; balls bounce off the frames of a real text field, switch and button, and a slider moves the field while its static body follows.
- **Native + 3D**: a 3D object viewer beside a native settings form (shape, PBR material, orbit and zoom camera, lights, shadows); liquid glass, a backdrop-blurred HUD and native controls over a live scene; native text and tappable emoji on `Panel3D` layers and texture panels.
- **State and logic:** state and bindings, functions and lambdas, list actions, `emit` (see `LoomPreviewPane.events`), `l10n` and `plural`, theme tokens and light/dark pairs, accessibility.
- **Also in Basics:** Charts, Storage, Loom Language, Async & Await, JSON, dates and types, and Parallel work and messages (a scoped runtime at user trust); further sections cover **Game core** and **Audio**, and Loom2D and Loom3D add soft bodies, ropes and cloth, fluids, a joints playground, fields and buoyancy, animated and glTF models, a character controller, vehicles and ragdolls, and flight.
- **Message Finder:** a courier fetches the best match for a search over messages the host supplies, through the library the host profile's tooling names (`tooling.galleryMessages`, with `messages.recent` and `messages.search`; `inbox` by default). The host implements those functions.

Gallery documents compile with app trust and the host's libraries. In a host they get the host's media and image sources, so Lottie, stickers and custom emoji are real; headless runs draw stubs.

## Catalog refresh

On macOS 10.15 and later, the default Demo browser resolves the Loom-demo commit before downloading. It fetches manifests and referenced files from that commit and stores the revision and SHA-256 file digests with the staged installation. When the same commit is returned on a later refresh, the browser checks both manifests and all referenced files against the stored digests before reusing the catalog. A missing or changed file triggers a fresh download. A failed or cancelled download leaves the previous catalog available.

If the commit lookup is unavailable, the browser uses the regular branch download. This is also the download path on earlier macOS versions and for custom download URLs. Set `LOOM_DEMOS_DIR` to read demos from a local checkout.

## Rules and pitfalls

- Gallery documents compile at app trust with the host's libraries; an example that works there may need grants or a higher trust than a plugin gets ([security.md](../security.md)).
- A page that is not warm stops its sources, timers and awaits; state that depends on a running source restarts when you return.
