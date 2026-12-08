#!/usr/bin/env bash
set -Eeuo pipefail

mkdir -p target/maestro-results
results=target/maestro-results

adb_bounded() {
  timeout --foreground 20s adb "$@"
}

collect_diagnostics() {
  echo "Collecting Android emulator diagnostics..."
  timeout --foreground 20s adb devices -l >"$results/adb-devices.txt" 2>&1 || true
  timeout --foreground 20s adb shell getprop >"$results/android-getprop.txt" 2>&1 || true
  timeout --foreground 20s adb shell pidof system_server >"$results/system-server-pid.txt" 2>&1 || true
  timeout --foreground 30s adb logcat -b crash -d >"$results/logcat-crash.txt" 2>&1 || true
  timeout --foreground 30s adb logcat -b events -d >"$results/logcat-events.txt" 2>&1 || true
  timeout --foreground 30s adb logcat -b system -d >"$results/logcat-system.txt" 2>&1 || true
}

# sys.boot_completed can remain 1 while Android's system_server is restarting.
# Require PackageManager to answer repeatedly from one stable system_server process.
wait_for_package_manager() {
  local previous_pid=""
  local stable_checks=0
  local attempt=0
  local current_pid=""
  while [ "$attempt" -lt 120 ]; do
    attempt=$((attempt + 1))
    current_pid="$(timeout --foreground 15s adb shell pidof system_server 2>/dev/null | tr -d '\r' || true)"
    if [ -n "$current_pid" ] && timeout --foreground 15s adb shell cmd package list packages >/dev/null 2>&1; then
      if [ "$current_pid" = "$previous_pid" ]; then
        stable_checks=$((stable_checks + 1))
      else
        previous_pid="$current_pid"
        stable_checks=1
      fi
      if [ "$stable_checks" -ge 6 ]; then
        echo "PackageManager is ready (system_server PID $current_pid; six stable checks)."
        return 0
      fi
    else
      previous_pid=""
      stable_checks=0
    fi
    sleep 2
  done
  echo "PackageManager did not become stable within 4 minutes."
  collect_diagnostics
  return 1
}

shopt -s nullglob
apks=(target/android/*.apk)
if [ "${#apks[@]}" -ne 1 ]; then
  printf 'Expected exactly one emulator APK, found %s:\n' "${#apks[@]}" >&2
  printf '  %s\n' "${apks[@]}" >&2
  collect_diagnostics
  exit 1
fi
apk="${apks[0]}"
echo "Installing emulator APK: $apk"

wait_for_package_manager
install_log="$results/adb-install.log"
: >"$install_log"
if timeout --foreground 120s adb install --no-streaming -r "$apk" >"$install_log" 2>&1; then
  cat "$install_log"
else
  install_status=$?
  cat "$install_log"
  if ! grep -Eq "Failure calling service package: Broken pipe|Can't find service: package|Cannot access system provider" "$install_log"; then
    echo "APK installation failed (exit $install_status) for a reason other than a transient Android framework restart."
    collect_diagnostics
    exit "$install_status"
  fi

  echo "Android framework/package service restarted during installation; collecting diagnostics and retrying once."
  collect_diagnostics
  if ! wait_for_package_manager; then
    echo "PackageManager did not recover; retry skipped."
    exit 1
  fi

  if timeout --foreground 120s adb install --no-streaming -r "$apk" >>"$install_log" 2>&1; then
    cat "$install_log"
  else
    retry_status=$?
    cat "$install_log"
    echo "APK installation retry failed (exit $retry_status); preserving diagnostics."
    collect_diagnostics
    exit "$retry_status"
  fi
fi

if ! timeout --foreground 30s adb shell monkey -p io.github.juanluci.starling.preview2 -c android.intent.category.LAUNCHER 1; then
  echo "Could not launch the Preview package."
  collect_diagnostics
  exit 1
fi
sleep 15
if ! timeout --foreground 30s adb shell dumpsys activity activities | grep -F 'io.github.juanluci.starling.preview2'; then
  echo "Preview activity was not found in the activity dump."
  collect_diagnostics
  exit 1
fi
timeout --foreground 30s adb exec-out screencap -p >"$results/starling-launch.png"
collect_diagnostics
