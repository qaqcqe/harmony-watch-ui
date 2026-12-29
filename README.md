# harmony-watch-ui

A small GPU UI kit in Rust for round HarmonyOS watches. It draws the whole screen of an app through an ArkUI `XComponent`
with [wgpu](https://github.com/gfx-rs/wgpu), and leaves to ArkTS only what the platform owns: network, location,
reminders, the microphone.

Built for and judged on a **Huawei Watch 5** (HarmonyOS 5.1, API 19, round 466 × 466 px = 233 vp, Mali-G310).

> Status: **proof of concept passed, kit not written yet.** See [docs/poc-2026-12-29.md](docs/poc-2026-12-29.md).

## Why

ArkUI is fine, but an app that grows screen by screen drifts: colours, sizes and corners get written by hand.
A small set of components that all read one typed design keeps an app coherent. This kit does that for the watch,
with the watch's own constraints first: a round screen, a crown, a battery.

## Principles

- **The look is a typed value.** A `Theme` holds colours by role, `Metrics` hold sizes per `Size`
  (xs / sm / md / lg). Components read them; no component builds a colour or a size of its own.
- **Behaviour and looks are separate layers.** `base` knows pressing, scrolling, the crown and hit testing;
  `components` give them a look.
- **One drawing primitive.** Rounded rectangles, borders and shadows are drawn by signed distance in one pipeline.
- **Every component is in the gallery**, rendered on the device and headless, and judged by image.

## What "for the watch" means here

- **Draw only on change.** No render loop: a frame is drawn when data, a touch, the crown or the size changes, and
  frame callbacks run only while something moves.
- **System font and symbols.** Text uses the watch's own `HarmonyOS_Sans.ttf` (a variable font, weights 40–900,
  full Vietnamese) read at run time; it is not bundled here (its licence does not allow it).
- **Round first.** Layout knows the inscribed circle: the usable width at each height.
- **Few dependencies.** wgpu (Vulkan, GLES), a font rasteriser, NAPI by hand. No winit, no accessibility tree yet,
  no clipboard, no desktop widgets.

## Layout

```text
crates/wui
├── theme       colours by role, metrics by Size
├── layout      column, row, stack; the round screen's inscribed circle
├── scene       quads, glyph runs, icons
├── render      wgpu: one quad pipeline, one glyph atlas; draws on demand
├── text        variable TTF, atlas, measure and wrap
├── base        press, scroll with inertia, crown, hit testing
├── components  Button, IconButton, EdgeButton, ListItem, Tabs, Toast, Badge, Empty, Card
├── gallery     every component, with fake data
└── ohos        NAPI module and XComponent glue (only on target_env = "ohos")
```

## Building

```sh
rustup target add aarch64-unknown-linux-ohos   # rust-toolchain.toml pins 1.100.1
cargo test                                      # host: layout, theme rules, gallery snapshots
```

Cross-compiling for the watch needs the HarmonyOS SDK's `aarch64-unknown-linux-ohos-clang` as the linker
(`native/llvm/bin` in the SDK), set in `.cargo/config.toml` of the app that links the kit.

## Licence

MIT. HarmonyOS Sans and HarmonyOS symbols belong to Huawei and are read from the device, never shipped here.
