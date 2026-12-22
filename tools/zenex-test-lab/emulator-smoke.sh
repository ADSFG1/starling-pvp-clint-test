#!/usr/bin/env bash
set -u
APK_PATH="${1:?usage: emulator-smoke.sh path/to/apk}"
OUT="${RUNNER_TEMP:-/tmp}/zenex-emulator-evidence"
mkdir -p "$OUT"
exec > >(tee "$OUT/smoke.log") 2>&1

echo "ZENEX_TEST_LAB_KIND=EMULATOR_CAPTURE"
echo "UTC=$(date -u +%FT%TZ)"
echo "COMMIT=$(git rev-parse HEAD 2>/dev/null || echo unknown)"
echo "APK=$APK_PATH"
sha256sum "$APK_PATH" | tee "$OUT/apk-sha256.txt"

run() {
  echo "+ $*"
  "$@"
  rc=$?
  echo "EXIT_CODE=$rc"
  return 0
}

run adb devices -l
run adb shell getprop ro.build.version.release
run adb shell getprop ro.build.version.sdk
run adb shell getprop ro.product.cpu.abi
run adb shell pm list features
adb shell pm list features > "$OUT/device-features.txt" 2>&1 || true
grep -i vulkan "$OUT/device-features.txt" || true

echo "Installing APK"
adb install -r "$APK_PATH" > "$OUT/install.txt" 2>&1
install_rc=$?
cat "$OUT/install.txt"
echo "INSTALL_EXIT_CODE=$install_rc"

if [ "$install_rc" -eq 0 ]; then
  PACKAGE="io.github.juanluci.starling.preview"
  echo "Launching $PACKAGE"
  adb logcat -c || true
  adb shell monkey -p "$PACKAGE" 1 > "$OUT/launch.txt" 2>&1
  launch_rc=$?
  cat "$OUT/launch.txt"
  echo "LAUNCH_EXIT_CODE=$launch_rc"
  sleep 25
  adb shell screencap -p /sdcard/zenex-after-launch.png || true
  adb pull /sdcard/zenex-after-launch.png "$OUT/zenex-after-launch.png" || true
  adb shell dumpsys activity activities > "$OUT/activities.txt" 2>&1 || true
  adb shell dumpsys window windows > "$OUT/windows.txt" 2>&1 || true
  adb shell pidof "$PACKAGE" > "$OUT/app-pid.txt" 2>&1 || true
  adb logcat -d -v threadtime > "$OUT/logcat.txt" 2>&1 || true
else
  echo "Launch skipped because installation failed."
fi

{
  echo "# Zenex Android emulator smoke report"
  echo
  echo "- Evidence type: EMULATOR_CAPTURE (not a physical-device screenshot)"
  echo "- Commit: $(git rev-parse HEAD 2>/dev/null || echo unknown)"
  echo "- APK SHA-256: $(cut -d' ' -f1 "$OUT/apk-sha256.txt")"
  echo "- Install exit code: $install_rc"
  echo "- App package: io.github.juanluci.starling.preview"
  echo "- Vulkan feature declaration: $(grep -i vulkan "$OUT/device-features.txt" | tr '\n' ' ' || echo 'not reported')"
  if [ -s "$OUT/app-pid.txt" ]; then
    echo "- App process after 25 seconds: present"
  else
    echo "- App process after 25 seconds: not detected"
  fi
  echo
  echo "This is a launch smoke test only. It does not prove in-game rendering, touch behavior, or gameplay."
} > "$OUT/REPORT.md"

cat "$OUT/REPORT.md"
echo "Evidence directory: $OUT"
