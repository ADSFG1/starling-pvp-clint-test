#!/usr/bin/env python3
"""Capture reproducible Android emulator evidence for the Zenex client."""
from __future__ import annotations

import argparse
import atexit
import hashlib
import json
import os
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

PACKAGE = "io.github.juanluci.starling.preview"


def run(args: list[str], *, timeout: int = 90, check: bool = False) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(args, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            timeout=timeout, check=False)
    if check and result.returncode:
        raise RuntimeError(f"Command failed ({result.returncode}): {' '.join(args)}\n{result.stdout[-4000:]}")
    return result


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--apk-dir", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--defer-recording-finalize", action="store_true",
                        help="Keep the emulator recording alive for the following Gemini step.")
    args = parser.parse_args()
    apk_dir, out = Path(args.apk_dir), Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    report: dict = {
        "schema": "zenex-android-lab-evidence-v1",
        "evidence_kind": "EMULATOR_CAPTURE",
        "client": "Zenex",
        "package": PACKAGE,
        "captured_at": datetime.now(timezone.utc).isoformat(),
        "commit": os.getenv("GITHUB_SHA"),
        "run_id": os.getenv("GITHUB_RUN_ID"),
        "checks": {},
        "gameplay_status": "BLOCKED",
        "gameplay_reason": "No user-owned Minecraft game files or prepared test world are provided to this CI job.",
    }
    # build_apk.py leaves intermediate APK containers (base.apk, unsigned.apk, aligned.apk)
    # beside the final signed variant. Never let the emulator install one of those by accident.
    apks = sorted(p for p in apk_dir.glob("starling-preview-*.apk") if p.is_file())
    if len(apks) != 1:
        report["checks"]["apk_found"] = {
            "status": "FAIL",
            "detail": f"Expected exactly one signed Starling Preview APK in {apk_dir}; found {[p.name for p in apks]}",
        }
        (out / "evidence.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        return 1

    apk = apks[0]
    report["apk"] = {"name": apk.name, "sha256": sha256(apk), "bytes": apk.stat().st_size}
    report["checks"]["apk_found"] = {"status": "PASS", "detail": apk.name}

    boot = run(["adb", "shell", "getprop", "sys.boot_completed"])
    report["emulator_boot"] = boot.stdout.strip()
    if boot.stdout.strip() != "1":
        report["checks"]["emulator_boot"] = {"status": "FAIL", "detail": boot.stdout.strip()}
        (out / "evidence.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        return 1
    report["checks"]["emulator_boot"] = {"status": "PASS"}

    # Keep approximately the same logical viewport as a Pixel 2 while reducing screenshot
    # pixels sent to Gemini. This affects emulator evidence only, not the user's device.
    size = run(["adb", "shell", "wm", "size", "720x1280"])
    density = run(["adb", "shell", "wm", "density", "280"])
    report["display_profile"] = {
        "requested_size": "720x1280",
        "requested_density_dpi": 280,
        "size_output": size.stdout.strip(),
        "density_output": density.stdout.strip(),
        "purpose": "Lower visual token cost while preserving approximate logical dp viewport.",
    }
    if size.returncode or density.returncode:
        report["checks"]["display_profile"] = {
            "status": "WARN", "detail": "Could not apply the reduced emulator capture profile."
        }
    else:
        report["checks"]["display_profile"] = {"status": "PASS"}

    # Confirm Package Manager is responsive before transferring the large APK.
    pm_ready = run(["adb", "shell", "pm", "path", "android"], timeout=60)
    (out / "package-manager-ready.txt").write_text(pm_ready.stdout, encoding="utf-8")
    if pm_ready.returncode != 0 or "package:" not in pm_ready.stdout:
        report["checks"]["apk_install"] = {
            "status": "FAIL",
            "detail": "Android Package Manager did not respond with the framework package path. "
                      + pm_ready.stdout[-2000:],
        }
        (out / "evidence.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        return 1

    # On slow TCG-only hosted runners, ADB streaming can stall while the emulator is
    # CPU-saturated. Push the APK first, then ask Package Manager to install the device copy.
    install_output = ""
    install_timed_out = False
    try:
        install = run(["adb", "install", "--no-streaming", "-r", str(apk)], timeout=600)
        install_output = install.stdout
        install_ok = install.returncode == 0 and "Success" in install.stdout
    except subprocess.TimeoutExpired as exc:
        install_timed_out = True
        captured = exc.stdout or ""
        install_output = captured.decode("utf-8", errors="replace") if isinstance(captured, bytes) else str(captured)
        install_ok = False

    (out / "install-output.txt").write_text(install_output, encoding="utf-8")
    report["checks"]["apk_install"] = {
        "status": "PASS" if install_ok else "FAIL",
        "detail": install_output[-3000:],
        "method": "adb install --no-streaming -r",
        "timeout_seconds": 600,
        "timed_out": install_timed_out,
    }
    if not install_ok:
        diagnostics = []
        for label, command in (
            ("adb_devices", ["adb", "devices", "-l"]),
            ("device_state", ["adb", "get-state"]),
            ("data_partition", ["adb", "shell", "df", "-h", "/data"]),
            ("package_manager", ["adb", "shell", "getprop", "init.svc.installd"]),
            ("package_manager_process", ["adb", "shell", "pidof", "system_server"]),
        ):
            try:
                result = run(command, timeout=25)
                diagnostics.append(f"### {label} (exit {result.returncode})\\n{result.stdout[-2500:]}")
            except Exception as exc:
                diagnostics.append(f"### {label}\\n{type(exc).__name__}: {exc}")
        try:
            logcat = run(["adb", "logcat", "-d", "-t", "2500"], timeout=35)
            (out / "install-logcat.txt").write_text(logcat.stdout, encoding="utf-8")
        except Exception as exc:
            diagnostics.append(f"### install_logcat\\n{type(exc).__name__}: {exc}")
        (out / "install-diagnostics.txt").write_text("\\n\\n".join(diagnostics), encoding="utf-8")
        report["checks"]["install_diagnostics"] = {
            "status": "CAPTURED",
            "detail": "ADB state, /data capacity, Package Manager process and logcat captured.",
        }
        (out / "evidence.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        return 1

    # Keep the adb shell process attached to the host runner. Backgrounding
    # screenrecord inside Android's short-lived shell causes Android to reap it
    # when the shell exits, leaving no MP4 to pull.
    recording_path = "/sdcard/zenex-session.mp4"
    recording_log_path = out / "zenex-screenrecord.log"
    recording_log = recording_log_path.open("w", encoding="utf-8")
    recording_process = subprocess.Popen(
        ["adb", "shell", "screenrecord", "--time-limit", "180", recording_path],
        stdin=subprocess.DEVNULL,
        stdout=recording_log,
        stderr=subprocess.STDOUT,
        text=True,
        start_new_session=True,
    )
    recorder_pid = None
    for _ in range(20):
        probe = run(["adb", "shell", "pidof", "screenrecord"], timeout=10)
        pid_candidates = probe.stdout.strip().split()
        if probe.returncode == 0 and pid_candidates and pid_candidates[0].isdigit():
            recorder_pid = int(pid_candidates[0])
            break
        if recording_process.poll() is not None:
            break
        time.sleep(1)

    recording_result: dict = {"status": "NOT_STARTED", "device_path": recording_path}
    def finish_recording() -> None:
        if recorder_pid is not None:
            # SIGINT makes screenrecord finalize the MP4 container cleanly.
            stop = run(["adb", "shell", "kill", "-2", str(recorder_pid)], timeout=15)
            recording_result["stop_output"] = stop.stdout[-1000:]
        try:
            recording_process.wait(timeout=25)
        except subprocess.TimeoutExpired:
            recording_process.terminate()
            try:
                recording_process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                recording_process.kill()
                recording_process.wait(timeout=5)
        recording_log.flush()
        recording_log.close()
        local_video = out / "zenex-session.mp4"
        pulled = run(["adb", "pull", recording_path, str(local_video)], timeout=60)
        if pulled.returncode == 0 and local_video.is_file() and local_video.stat().st_size > 1024:
            with local_video.open("rb") as stream:
                header = stream.read(12)
            valid_mp4 = len(header) == 12 and header[4:8] == b"ftyp"
        else:
            valid_mp4 = False
        if valid_mp4:
            recording_result.update({
                "status": "PASS",
                "path": local_video.name,
                "bytes": local_video.stat().st_size,
                "sha256": sha256(local_video),
                "max_duration_seconds": 180,
            })
        else:
            recording_result.update({
                "status": "WARN",
                "detail": (pulled.stdout[-1000:] or "No valid MP4 was produced.")
                          + "\\nScreenrecord output: " + recording_log_path.read_text(encoding="utf-8")[-1500:],
            })
        report["screen_recording"] = recording_result
        report["checks"]["screen_recording"] = {"status": recording_result["status"]}
        (out / "evidence.json").write_text(json.dumps(report, indent=2), encoding="utf-8")

    atexit.register(finish_recording)
    if recorder_pid is not None:
        recording_result["status"] = "RECORDING"
        recording_result["recorder_pid"] = recorder_pid
    else:
        start_log = run(["adb", "shell", "cat", recording_log_path], timeout=15)
        recording_result["status"] = "NOT_STARTED"
        recording_result["detail"] = (recording_start.stdout[-1000:] + "\n" + start_log.stdout[-1500:]).strip()
    run(["adb", "logcat", "-c"])
    launch = run(["adb", "shell", "monkey", "-p", PACKAGE, "1"], timeout=60)
    report["checks"]["launcher_start_request"] = {
        "status": "PASS" if launch.returncode == 0 else "FAIL",
        "detail": launch.stdout[-2000:],
    }
    time.sleep(45)
    pid = run(["adb", "shell", "pidof", PACKAGE])
    report["checks"]["launcher_process_alive"] = {
        "status": "PASS" if pid.stdout.strip() else "FAIL",
        "detail": pid.stdout.strip() or "No process found for the preview package after launch.",
    }
    screenshot = out / "zenex-launcher.png"
    raw = subprocess.run(["adb", "exec-out", "screencap", "-p"], stdout=subprocess.PIPE,
                         stderr=subprocess.PIPE, timeout=30, check=False)
    if raw.returncode == 0 and raw.stdout.startswith(bytes.fromhex("89504e470d0a1a0a")):
        screenshot.write_bytes(raw.stdout)
        report["screenshot"] = {"path": screenshot.name, "kind": "EMULATOR_CAPTURE"}
        report["checks"]["screenshot"] = {"status": "PASS", "detail": screenshot.name}
    else:
        report["checks"]["screenshot"] = {
            "status": "FAIL",
            "detail": raw.stderr.decode(errors="replace")[-1000:] or "ADB did not return a valid PNG screenshot.",
        }

    logs = run(["adb", "logcat", "-d", "-t", "6000"], timeout=45)
    (out / "logcat.txt").write_text(logs.stdout, encoding="utf-8")
    diagnostics = [line for line in logs.stdout.splitlines()
                   if any(term in line.lower() for term in ("fatal exception", "fatal signal", "vulkan", "crash", "unable to load"))]
    (out / "runtime-signals.txt").write_text("\n".join(diagnostics[-500:]), encoding="utf-8")
    report["runtime_signal_lines"] = len(diagnostics)
    report["checks"]["runtime_log_capture"] = {
        "status": "PASS" if logs.returncode == 0 else "FAIL",
        "detail": "Full logcat and filtered signals saved." if logs.returncode == 0
                  else f"adb logcat exited with status {logs.returncode}.",
    }
    report["checks"]["gameplay_world"] = {
        "status": "BLOCKED",
        "detail": report["gameplay_reason"],
    }
    # Gemini runs in the next workflow step. Keep screenrecord alive until its analysis
    # and input actions finish; a separate finalizer pulls the completed MP4 afterwards.
    if args.defer_recording_finalize and recorder_pid is not None:
        control = {
            "device_path": recording_path,
            "recorder_pid": recorder_pid,
            "started_at": datetime.now(timezone.utc).isoformat(),
            "max_duration_seconds": 180,
        }
        (out / "recording-control.json").write_text(json.dumps(control, indent=2), encoding="utf-8")
        recording_result.update({"status": "DEFERRED", "max_duration_seconds": 180})
        report["screen_recording"] = recording_result
        report["checks"]["screen_recording"] = {"status": "DEFERRED"}
        (out / "evidence.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        atexit.unregister(finish_recording)
    else:
        finish_recording()
        atexit.unregister(finish_recording)
    passed_recording = recording_result.get("status") in ("PASS", "DEFERRED")
    report["overall_smoke"] = "PASS" if all(
        report["checks"].get(key, {}).get("status") == "PASS"
        for key in ("apk_found", "emulator_boot", "apk_install", "launcher_start_request",
                    "launcher_process_alive", "screenshot", "runtime_log_capture")
    ) and passed_recording else "FAIL"
    (out / "evidence.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    return 0 if report["overall_smoke"] == "PASS" else 1


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(f"Zenex emulator capture failed: {exc}", file=sys.stderr)
        raise
