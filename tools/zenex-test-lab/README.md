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


## Control calibration

`controls-map.json` is the single source of truth for Gemini's known controls. Coordinates are deliberately unset until captured from a real emulator screenshot at the recorded display profile. The agent must not guess coordinates. Title-screen and in-world controls are calibrated separately, and a display/layout change invalidates the affected coordinates.

## Gemini token budget

The explorer uses a compact instruction and per-step brief, caps generated output at 640 tokens, limits a pass to 16 decisions, and records prompt/candidate/total token usage. The emulator capture profile targets 720x1280 at 280 dpi to reduce image-token cost while keeping approximately the Pixel 2 logical viewport. Exact duplicate screenshots stop exploration before another API request. The report preserves the current model/key slot, cursor, completed steps, findings, unresolved items, evidence paths, commit SHA, and cumulative token counts. API-key failures, quota exhaustion, model-not-found responses, and transient service/network errors are tracked separately for safer fallback.


## Superflat world fixture

`world-fixture-plan.json` records the intended 26.3 world without fabricating save files. The repository's native creation path supports the Flat preset, the default plains layers (bedrock, dirt, grass), Creative mode, and cheats enabled by Creative unless explicitly toggled off. The actual world must be created through the game's own Create New World flow and verified in the Select World list. The creative inventory depends on the real resource-backed `creative-inventory.json` catalog. The current APK-only CI job has no user-owned Minecraft resources, so world creation and inventory validation remain BLOCKED until those resources are available. Existing saves remain untouched; the existing ZIP backup operation is available if a backup becomes necessary.


## Persistent staged control learning

`control-curriculum.json` defines a progressive curriculum: observe screens → basic navigation → settings → world menus → simple in-world touch → gameplay basics → compound scenarios. Gemini is assigned one skill at a time and cannot skip prerequisites. The checkpoint stores semantic learned skills, attempts, stage position, evidence screenshots, and token usage across workflow runs. A skill is marked learned only when Gemini reports visible evidence and, for actions, a fresh emulator capture confirms a screen transition. Observation skills do not require an artificial tap.

Raw taps and swipes from an earlier emulator session are never replayed on a fresh emulator. Coordinates remain separate in `controls-map.json` and are usable only after real screenshot calibration. In-world stages remain locked until a real test world is explicitly verified. The curriculum file is validated by CI.
