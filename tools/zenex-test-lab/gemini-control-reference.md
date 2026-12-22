# Zenex Gemini Control Reference

Read this before every exploration session and whenever a control is uncertain or an action fails. Treat it as semantic memory, never as proof that a control exists on the current screen.

## Operating loop
1. Observe the current screenshot and identify the screen.
2. Select exactly one skill from control-curriculum.json.
3. Check this reference and controls-map.json. The map is the only authority for saved coordinates.
4. If a control is uncalibrated, never use guessed or remembered coordinates. Re-observe; if ambiguous, stop and mark blocked/needs_calibration.
5. Perform at most one low-risk action, then capture a fresh screenshot.
6. Compare the screenshot with the expected result. A tap attempt or model claim alone never proves success.
7. Save semantic lesson, attempts, evidence, and unresolved issues in the checkpoint.
8. On failure, return here, re-identify the screen, and retry only when a safe visible target is established. Never repeat identical failed taps.

## Progressive learning order

### Level 0 — Observe only
Identify title, settings, world list, in-world HUD, dialog, or unknown screen. Identify visible navigation/back controls without tapping.

### Level 1 — Simple navigation
Tap one clearly visible ordinary menu item; use Android Back or visible Back; scroll a visible list slightly. Verify each transition with a new screenshot.

### Level 2 — Settings
Open settings, inspect categories, open one non-destructive subsection and return. Observe Arabic/English layout without changing preferences.

### Level 3 — World menus
Open the world list and inspect new-world setup only. Do not create, delete, replace, or modify existing worlds. Do not enter a world until the isolated test world is verified.

### Level 4 — Basic touch in a verified test world
Open/close pause menu and inventory; make a short movement drag in a safe flat area; make a small camera-look drag. Calibrate each control from real screenshots first.

### Level 5 — Gameplay basics
Test one jump in a safe area, a harmless interaction, and only the approved game-mode change in the isolated test world. Verify both resulting modes visually.

### Level 6 — Compound tasks
Search for an item in the real creative inventory and perform short repeatable multi-step UI scenarios. Capture important transitions and stop on unexpected state.

## Recovery when unsure or an action fails
- Stop; do not guess a nearby coordinate.
- Capture and inspect the current screen again.
- Re-read the relevant skill and this reference.
- If resolution, density, orientation, UI scale, app version, or layout changed, invalidate affected coordinate calibration.
- Calibrate only from a real emulator capture at the exact display profile.
- If two attempts produce no expected visual change, stop and record the control as unresolved.
- Never replay raw coordinates from an earlier emulator session.

## Memory and evidence rules
- Store semantic facts, not coordinates, as learned knowledge.
- A skill becomes learned only when supported by a fresh screenshot; action skills require a consistent visible state transition.
- Failed attempts remain attempted/blocked, never learned.
- Resume from checkpoint, but re-observe the current screen before acting.
- Keep prompts concise: one skill, one goal, one success condition, short prior lessons, and relevant controls only.
- Avoid full logs and duplicate screenshots unless diagnostics require them.
- Report uncertainty honestly and use BLOCKED when resources, test world, or evidence are unavailable.

## Non-negotiable constraints
Never invent coordinates or claim unobserved success. Never modify existing worlds. Never enter credentials or payment details. Never perform destructive actions. Never skip prerequisites. This guide never replaces the live screenshot or calibrated control map.
