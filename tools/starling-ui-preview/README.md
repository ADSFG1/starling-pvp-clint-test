# Starling PvP UI Preview

An isolated Rust/egui preview app for iterating on the Starling PvP floating orb and
three-column menu without launching Minecraft or changing real game settings.

The app is deliberately outside the main Cargo workspace. It is a prototype and is not
wired into the live Starling renderer yet.

## Why egui

- `egui` provides the widgets and interaction model.
- `eframe` hosts the same UI on desktop and Android.
- `eframe` 0.38 uses `egui-wgpu` 0.38, which targets wgpu 30.
- This preview pins the same wgpu 30.0.1 and winit 0.30.13 versions used by Starling.

The Android target uses eframe's NativeActivity backend. The desktop binary is a convenient
fast iteration path; the Android library target is the device preview.

## Desktop preview

```sh
cargo run --manifest-path tools/starling-ui-preview/Cargo.toml
```

## Android preview

Install the Rust Android target and the Android SDK/NDK used by the project, then install
`cargo-apk`. From the repository root:

```sh
rustup target add aarch64-linux-android
cargo apk build --manifest-path tools/starling-ui-preview/Cargo.toml --lib
```

The APK is a separate test application. It does not replace or update the Starling launcher.

## What to inspect

- Drag the floating orb and tap it to open/close the panel.
- Switch categories and select features.
- Toggle a feature and adjust its size slider.
- Switch between dark/light and English/Arabic labels.
- Rotate to landscape and verify the three columns remain usable.

All settings are local mock values. No Minecraft connection, network requests, player data,
or live game settings are used.

## Current limitations

- This is a UI feasibility prototype, not a finished Starling integration.
- Arabic font shaping and right-to-left layout need visual validation on Android.
- The app needs a real Android build/device pass before the library can be approved for the
  in-game renderer.
- No performance claim is made until measured on target hardware.
