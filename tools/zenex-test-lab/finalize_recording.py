#!/usr/bin/env python3
"""Finalize and pull the external Android screen recording after Gemini finishes exploring."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from verify_mp4 import verify_mp4  # noqa: E402


def adb(serial: str, *args: str, timeout: int = 60) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(["adb", "-s", serial, *args], text=True, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, timeout=timeout, check=False)
    except subprocess.TimeoutExpired as exc:
        out = exc.stdout or ""
        if isinstance(out, bytes):
            out = out.decode("utf-8", "replace")
        return subprocess.CompletedProcess(args, 124, f"TIMEOUT after {timeout}s\n{out}", "")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    parser.add_argument("--serial", default=os.getenv("ANDROID_SERIAL", "emulator-5554"))
    args = parser.parse_args()
    out = Path(args.out)
    evidence_path = out / "evidence.json"
    control_path = out / "recording-control.json"
    if not control_path.is_file():
        print("No deferred screen recording was started; nothing to finalize.")
        return 0
    control = json.loads(control_path.read_text(encoding="utf-8"))
    serial = str(control.get("serial") or args.serial)
    device_path = str(control["device_path"])
    recorder_pid = int(control["recorder_pid"])

    state = adb(serial, "get-state", timeout=15)
    device_ok = state.returncode == 0 and state.stdout.strip() == "device"
    stop_output = ""
    alive_before = False
    if device_ok:
        cmdline = adb(serial, "shell", "sh", "-c",
                      f"if [ -d /proc/{recorder_pid} ]; then cat /proc/{recorder_pid}/cmdline; fi",
                      timeout=20).stdout
        alive_before = "screenrecord" in cmdline
        if alive_before:
            stop_output = adb(serial, "shell", "kill", "-2", str(recorder_pid),
                              timeout=20).stdout[-1200:]
            deadline = time.time() + 20
            while time.time() < deadline:
                probe = adb(serial, "shell", "sh", "-c",
                            f"[ -d /proc/{recorder_pid} ] && echo alive || echo gone",
                            timeout=15).stdout.strip()
                if probe == "gone":
                    break
                time.sleep(1)
        else:
            stop_output = (f"screenrecord pid {recorder_pid} was no longer running; cmdline="
                           + cmdline.strip()[-400:])

    local_video = out / "external" / "zenex-session.mp4"
    local_video.parent.mkdir(parents=True, exist_ok=True)
    pulled = None
    if device_ok:
        pulled = adb(serial, "pull", device_path, str(local_video), timeout=90)
    result: dict = {
        "status": "FAIL",
        "scope": "external_adb_screenrecord",
        "path": str(local_video.relative_to(out)) if local_video.is_file() else None,
        "bytes": local_video.stat().st_size if local_video.is_file() else 0,
        "sha256": sha256(local_video) if local_video.is_file() else None,
        "started_at": control.get("started_at"),
        "finalized_at": datetime.now(timezone.utc).isoformat(),
        "max_duration_seconds": control.get("max_duration_seconds", 180),
        "device_ready": device_ok,
        "alive_before_stop": alive_before,
        "stop_output": stop_output,
        "pull_output": pulled.stdout[-1200:] if pulled is not None else "device not ready",
    }
    if device_ok and pulled is not None and pulled.returncode == 0 and local_video.is_file():
        validation = verify_mp4(local_video, min_duration=1.0, min_frames=2,
                                require_motion=True)
        result["validation"] = validation
        if validation["valid"]:
            result["status"] = "PASS"
        else:
            result["detail"] = "Screenrecord MP4 failed validation: " + "; ".join(
                validation["errors"])
    else:
        result["detail"] = "Could not pull the recording from the device."
    report = json.loads(evidence_path.read_text(encoding="utf-8")) if evidence_path.is_file() else {}
    report["external_recording"] = result
    report.setdefault("checks", {})["screen_recording"] = {
        "status": result["status"],
        **({"detail": result["detail"]} if result.get("detail") else {}),
        "path": result.get("path"),
        "scope": result["scope"],
    }
    report["recording_scope"] = "external adb screenrecord across launcher and ADB exploration"
    required = ("apk_found", "emulator_boot", "boot_ready", "apk_install",
                "launcher_start_request", "game_activity_started", "launcher_process_alive",
                "screenshot", "runtime_log_capture", "screen_recording")
    report["overall_smoke"] = "PASS" if all(
        report["checks"].get(key, {}).get("status") == "PASS" for key in required
    ) else "FAIL"
    evidence_path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    external_path = out / "external" / "external-report.json"
    if external_path.is_file():
        external = json.loads(external_path.read_text(encoding="utf-8"))
        external["checks"] = {k: v for k, v in report["checks"].items() if k in required}
        external["external_recording"] = result
        external["overall_smoke"] = report["overall_smoke"]
        external_path.write_text(json.dumps(external, ensure_ascii=False, indent=2),
                                 encoding="utf-8")
    control["finalized"] = True
    control["finalized_at"] = result["finalized_at"]
    control_path.write_text(json.dumps(control, indent=2), encoding="utf-8")
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0 if result["status"] == "PASS" else 1


if __name__ == "__main__":
    raise SystemExit(main())
