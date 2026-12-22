#!/usr/bin/env python3
"""Finalize and pull the Android screen recording after Gemini finishes exploring."""
from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import time
from datetime import datetime, timezone
from pathlib import Path


def adb(*args: str, timeout: int = 60) -> subprocess.CompletedProcess[str]:
    return subprocess.run(["adb", *args], text=True, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, timeout=timeout, check=False)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    out = Path(args.out)
    evidence_path = out / "evidence.json"
    control_path = out / "recording-control.json"
    if not control_path.is_file():
        print("No deferred screen recording was started; nothing to finalize.")
        return 0

    control = json.loads(control_path.read_text(encoding="utf-8"))
    device_path = str(control["device_path"])
    recorder_pid = int(control["recorder_pid"])
    stopped = adb("shell", "kill", "-2", str(recorder_pid), timeout=20)
    time.sleep(3)
    local_video = out / "zenex-session.mp4"
    pulled = adb("pull", device_path, str(local_video), timeout=90)
    result = {
        "status": "PASS" if pulled.returncode == 0 and local_video.is_file()
                  and local_video.stat().st_size > 1024 else "WARN",
        "path": local_video.name if local_video.is_file() else None,
        "bytes": local_video.stat().st_size if local_video.is_file() else 0,
        "sha256": sha256(local_video) if local_video.is_file() and local_video.stat().st_size else None,
        "started_at": control.get("started_at"),
        "finalized_at": datetime.now(timezone.utc).isoformat(),
        "max_duration_seconds": control.get("max_duration_seconds", 180),
        "stop_output": stopped.stdout[-1200:],
        "pull_output": pulled.stdout[-1200:],
    }
    report = json.loads(evidence_path.read_text(encoding="utf-8")) if evidence_path.is_file() else {}
    report["screen_recording"] = result
    report.setdefault("checks", {})["screen_recording"] = {"status": result["status"]}
    report["recording_scope"] = "launcher smoke test plus Gemini visual exploration and its ADB actions"
    evidence_path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    control["finalized"] = True
    control["finalized_at"] = result["finalized_at"]
    control_path.write_text(json.dumps(control, indent=2), encoding="utf-8")
    print(json.dumps(result, ensure_ascii=False))
    return 0 if result["status"] == "PASS" else 1


if __name__ == "__main__":
    raise SystemExit(main())
