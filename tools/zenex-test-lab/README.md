# Zenex Android test lab

This isolated branch contains the Android emulator test harness for the Zenex client.

## Scope of the first pass

- Build the existing Preview APK for the Android Emulator's `x86_64` ABI using the repository's pinned Android SDK/NDK and Rust toolchain.
- Boot an Android 35 Google APIs x86_64 emulator using software Vulkan-capable graphics where available.
- Install and launch the APK, then preserve a real emulator screenshot, APK SHA-256, and logcat.
- Upload all evidence as a GitHub Actions artifact tied to the workflow run and commit.

## Evidence labels

- `EMULATOR_CAPTURE`: captured from the running Android Emulator.
- `REAL_DEVICE`: captured from a physical Android device.
- `AI_MOCKUP_NOT_RUNTIME_EVIDENCE`: generated illustration only; never proof of runtime behaviour.

## Known boundary

The APK does not contain Minecraft game files. A successful launcher smoke test does not prove that a world loads, that Vulkan rendering works in a real gameplay scene, or that touch-driven in-game features pass. Those checks remain BLOCKED until a lawful test fixture and repeatable world setup are available. The harness must report that boundary rather than fabricate a pass.

## Run

Push a commit to `test-lab/zenex-android-gemini`, or use Actions → Zenex Android test lab → Run workflow.

The first run is a compatibility experiment. If the emulator cannot satisfy the APK's Vulkan feature requirement or the software renderer fails, the evidence artifact should preserve the install/logcat failure for diagnosis.
