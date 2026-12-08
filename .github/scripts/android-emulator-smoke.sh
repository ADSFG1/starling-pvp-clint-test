#!/usr/bin/env bash
set -Eeuo pipefail

mkdir -p target/maestro-results

# sys.boot_completed can remain 1 while Android's system_server is restarting.
# Require PackageManager to answer repeatedly from one stable system_server process.
wait_for_package_manager() {
  local previous_pid=""
  local stable_checks=0
  local attempt=0
  local current_pid=""
  while [ "$attempt" -lt 90 ]; do
    attempt=$((attempt + 1))
    current_pid="$(adb shell pidof system_server 2>/dev/null | tr -d '\r' || true)"
    if [ -n "$current_pid" ] && adb shell cmd package list packages >/dev/null 2>&1; then
      if [ "$current_pid" = "$previous_pid" ]; then
        stable_checks=$((stable_checks + 1))
      else
        previous_pid="$current_pid"
        stable_checks=1
      fi
      if [ "$stable_checks" -ge 3 ]; then
        echo "PackageManager is ready (system_server PID $current_pid)."
        return 0
      fi
    else
      previous_pid=""
      stable_checks=0
    fi
    sleep 2
  done
  echo "PackageManager did not become stable."
  return 1
}

wait_for_package_manager
install_log=target/maestro-results/adb-install.log
if ! adb install --no-streaming -r target/android/*.apk >"$install_log" 2>&1; then
  cat "$install_log"
  if ! grep -Eq "Failure calling service package: Broken pipe|Can't find service: package|Cannot access system provider" "$install_log"; then
    echo "APK installation failed for a reason other than a transient Android framework restart."
    adb logcat -b crash -d > target/maestro-results/logcat-crash.txt || true
    adb logcat -b events -d > target/maestro-results/logcat-events.txt || true
    exit 1
  fi

  echo "Android framework/package service restarted during installation; collecting diagnostics and retrying once."
  adb logcat -b crash -d > target/maestro-results/logcat-crash.txt || true
  adb logcat -b events -d > target/maestro-results/logcat-events.txt || true
  wait_for_package_manager
  adb install --no-streaming -r target/android/*.apk >>"$install_log" 2>&1
  cat "$install_log"
fi

adb shell monkey -p io.github.juanluci.starling.preview2 -c android.intent.category.LAUNCHER 1
sleep 15
adb shell dumpsys activity activities | grep -F 'io.github.juanluci.starling.preview2'
adb exec-out screencap -p > target/maestro-results/starling-launch.png
adb logcat -b crash -d > target/maestro-results/logcat-crash.txt || true
