#!/usr/bin/env python3
"""Capture reproducible Android emulator evidence for the Zenex client.

The external emulator recording (`adb shell screenrecord`) is kept independent from the in-app
screen recorder (MediaProjection/MediaRecorder, verified at runtime on a physical Android device).
Every phase checks the ADB device first, waits for real readiness instead of fixed sleeps, and the
pulled MP4 is validated by fully decoding it with ffprobe/ffmpeg (verify_mp4.py).
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import time
import traceback
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from verify_mp4 import verify_mp4  # noqa: E402

PACKAGE = "io.github.juanluci.starling.preview"
GAME_ACTIVITY = "io.github.juanluci.starling.GameActivity"
LAUNCHER_ACTIVITY = "io.github.juanluci.starling.LauncherActivity"
SERIAL = "emulator-5554"


def run(args: list[str], *, timeout: int = 90) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(args, text=True, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, timeout=timeout, check=False)
    except subprocess.TimeoutExpired as exc:
        out = exc.stdout or ""
        if isinstance(out, bytes):
            out = out.decode("utf-8", "replace")
        return subprocess.CompletedProcess(args, 124, f"TIMEOUT after {timeout}s\n{out}", "")


def adb(*args: str, timeout: int = 90) -> subprocess.CompletedProcess[str]:
    return run(["adb", "-s", SERIAL, *args], timeout=timeout)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def device_state() -> tuple[bool, str]:
    result = run(["adb", "-s", SERIAL, "get-state"], timeout=15)
    state = result.stdout.strip().splitlines()[-1] if result.stdout.strip() else "unknown"
    return result.returncode == 0 and state == "device", state


def device_diagnostics(label: str, report: dict, out: Path) -> dict:
    devices = run(["adb", "devices", "-l"], timeout=20).stdout
    state_ok, state = device_state()
    entry = {
        "label": label,
        "at": datetime.now(timezone.utc).isoformat(),
        "adb_devices": devices.strip(),
        "get_state": state,
        "device_ready": state_ok,
    }
    report.setdefault("device_checks", []).append(entry)
    with (out / "external" / "adb-device-history.txt").open("a", encoding="utf-8") as log:
        log.write(f"--- {label} @ {entry['at']} (ready={state_ok}, state={state})\n")
        log.write(devices.rstrip() + "\n")
    return entry


def require_device(stage: str, report: dict, out: Path, check: str) -> bool:
    ok, state = device_state()
    if not ok:
        report["checks"][check] = {
            "status": "FAIL",
            "detail": f"ADB device {SERIAL} was not ready at {stage} (state={state!r}).",
        }
        device_diagnostics(f"{stage}: device lost", report, out)
        return False
    return True


class ExternalScreenRecord:
    """The external adb screenrecord capture, independent from the in-app recorder."""

    def __init__(self, out_dir: Path, device_path: str, max_duration: int = 180):
        self.out_dir = out_dir
        self.device_path = device_path
        self.max_duration = max_duration
        self.log_path = out_dir / "zenex-screenrecord.log"
        self.video_path = out_dir / "zenex-session.mp4"
        self.log_file = None
        self.proc: subprocess.Popen[str] | None = None
        self.pid: int | None = None
        self.started_at: str | None = None
        self.finished = False
        self.deferred = False
        self.result: dict = {
            "status": "NOT_STARTED",
            "scope": "external_adb_screenrecord",
            "device_path": device_path,
            "max_duration_seconds": max_duration,
        }

    def _log_tail(self) -> str:
        try:
            return self.log_path.read_text(encoding="utf-8", errors="replace")[-2000:]
        except OSError:
            return ""

    def _alive(self) -> tuple[bool, str]:
        if self.pid is None:
            return False, "no pid"
        probe = adb("shell", "sh", "-c",
                    f"if [ -d /proc/{self.pid} ]; then cat /proc/{self.pid}/cmdline; fi",
                    timeout=20)
        text = probe.stdout.replace("\r", "")
        if probe.returncode == 0 and "screenrecord" in text:
            return True, text.replace("\x00", " ").strip()
        return False, probe.stdout.strip()[-400:] or "process gone"

    def start(self, report: dict) -> bool:
        adb("shell", "rm", "-f", self.device_path, timeout=30)
        self.log_file = self.log_path.open("w", encoding="utf-8")
        self.started_at = datetime.now(timezone.utc).isoformat()
        self.proc = subprocess.Popen(
            ["adb", "-s", SERIAL, "shell", "screenrecord", "--time-limit",
             str(self.max_duration), self.device_path],
            stdin=subprocess.DEVNULL, stdout=self.log_file, stderr=subprocess.STDOUT,
            text=True, start_new_session=True,
        )
        deadline = time.time() + 15
        while time.time() < deadline:
            probe = adb("shell", "pidof", "screenrecord", timeout=20)
            for candidate in probe.stdout.strip().split():
                if not candidate.isdigit():
                    continue
                self.pid = int(candidate)
                alive, cmdline = self._alive()
                if alive:
                    break
                self.pid = None
            if self.pid is not None:
                break
            if self.proc.poll() is not None:
                break
            time.sleep(1)
        if self.pid is not None:
            self.result.update({
                "status": "RECORDING",
                "recorder_pid": self.pid,
                "started_at": self.started_at,
                "command": f"adb -s {SERIAL} shell screenrecord --time-limit {self.max_duration} {self.device_path}",
            })
            return True
        self.result.update({
            "status": "FAIL",
            "detail": "screenrecord did not stay running on the device.",
            "screenrecord_exit_code": self.proc.poll() if self.proc else None,
            "screenrecord_output_tail": self._log_tail(),
        })
        return False

    def finish(self, report: dict, out: Path) -> None:
        if self.finished or self.deferred:
            return
        self.finished = True
        stop_info: dict = {}
        alive, detail = self._alive()
        stop_info["alive_before_stop"] = alive
        stop_info["alive_detail"] = detail
        if self.pid is not None and alive:
            # SIGINT lets screenrecord finalize the MP4 container cleanly.
            stop = adb("shell", "kill", "-2", str(self.pid), timeout=20)
            stop_info["stop_exit"] = stop.returncode
            stop_info["stop_output"] = stop.stdout[-800:]
        if self.proc is not None:
            try:
                self.proc.wait(timeout=20)
                stop_info["adb_shell_exit"] = self.proc.returncode
            except subprocess.TimeoutExpired:
                self.proc.terminate()
                try:
                    self.proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    self.proc.kill()
                    self.proc.wait(timeout=5)
                stop_info["adb_shell_exit"] = "terminated_after_timeout"
        if self.log_file is not None:
            try:
                self.log_file.flush()
                self.log_file.close()
            except OSError:
                pass
        stop_info["screenrecord_output_tail"] = self._log_tail()
        self.result["stop"] = stop_info
        self.result["ended_at"] = datetime.now(timezone.utc).isoformat()

        ready, state = device_state()
        if not ready:
            self.result.update({
                "status": "FAIL",
                "detail": f"ADB device {SERIAL} was lost before the recording could be pulled "
                          f"(state={state!r}).",
            })
            report["external_recording"] = self.result
            report["checks"]["screen_recording"] = {
                "status": "FAIL", "detail": self.result["detail"]}
            return
        stat = adb("shell", "ls", "-l", self.device_path, timeout=30)
        self.result["device_file_before_pull"] = stat.stdout.strip()[-800:]
        pulled = adb("pull", self.device_path, str(self.video_path), timeout=90)
        self.result["pull_exit"] = pulled.returncode
        self.result["pull_output"] = pulled.stdout.strip()[-1200:]
        if pulled.returncode != 0 or not self.video_path.is_file():
            self.result.update({
                "status": "FAIL",
                "detail": "Screenrecord file could not be pulled from the device. "
                          + (pulled.stdout.strip()[-800:] or self._log_tail()),
            })
        else:
            self.result["bytes"] = self.video_path.stat().st_size
            self.result["sha256"] = sha256(self.video_path)
            self.result["path"] = str(self.video_path.relative_to(out))
            validation = verify_mp4(
                self.video_path, min_duration=1.0, min_frames=2, require_motion=True,
            )
            self.result["validation"] = validation
            if validation["valid"]:
                self.result["status"] = "PASS"
            else:
                self.result.update({
                    "status": "FAIL",
                    "detail": "Screenrecord MP4 failed validation: "
                              + "; ".join(validation["errors"]),
                })
        report["external_recording"] = self.result
        report["checks"]["screen_recording"] = {
            "status": self.result["status"],
            **({"detail": self.result["detail"]} if self.result.get("detail") else {}),
            "path": self.result.get("path"),
            "scope": self.result["scope"],
        }


def wait_for_boot(report: dict, out: Path, timeout: int = 240) -> bool:
    started = time.time()
    deadline = started + timeout
    samples: list[dict] = []
    booted = False
    bootanim_stopped = False
    pm_ready = False
    while time.time() < deadline:
        ok, state = device_state()
        if not ok:
            samples.append({"t": round(time.time() - started, 1), "device": state})
            time.sleep(3)
            continue
        prop = adb("shell", "getprop", "sys.boot_completed", timeout=20).stdout.strip()
        anim = adb("shell", "getprop", "init.svc.bootanim", timeout=20).stdout.strip()
        pm = adb("shell", "pm", "path", "android", timeout=40)
        booted = prop == "1"
        bootanim_stopped = anim in ("stopped", "")
        pm_ready = pm.returncode == 0 and "package:" in pm.stdout
        samples.append({
            "t": round(time.time() - started, 1),
            "device": "device", "sys.boot_completed": prop,
            "bootanim": anim, "pm_ready": pm_ready,
        })
        if booted and bootanim_stopped and pm_ready:
            break
        time.sleep(3)
    elapsed = round(time.time() - started, 1)
    report["boot_wait"] = {
        "elapsed_seconds": elapsed,
        "samples": samples[-40:],
        "sys.boot_completed": booted,
        "boot_animation_stopped": bootanim_stopped,
        "package_manager_ready": pm_ready,
    }
    (out / "external" / "boot-wait.json").write_text(
        json.dumps(report["boot_wait"], indent=2), encoding="utf-8")
    if not booted:
        report["checks"]["emulator_boot"] = {
            "status": "FAIL",
            "detail": f"sys.boot_completed never became 1 within {timeout}s ({samples[-1:]})",
        }
    else:
        report["checks"]["emulator_boot"] = {"status": "PASS", "detail": "sys.boot_completed=1"}
    if booted and bootanim_stopped and pm_ready:
        report["checks"]["boot_ready"] = {
            "status": "PASS",
            "detail": f"boot animation stopped and Package Manager ready in {elapsed}s",
        }
        return True
    report["checks"]["boot_ready"] = {
        "status": "FAIL",
        "detail": f"booted={booted}, bootanim_stopped={bootanim_stopped}, "
                  f"package_manager_ready={pm_ready} after {elapsed}s",
    }
    return False


def resolve_launcher_component() -> tuple[str, str]:
    resolved = adb("shell", "cmd", "package", "resolve-activity", "--brief",
                   "-a", "android.intent.action.MAIN", "-c",
                   "android.intent.category.LAUNCHER", PACKAGE, timeout=60)
    component = ""
    for line in resolved.stdout.splitlines():
        line = line.strip()
        if "/" in line and not line.startswith("priority=") and " " not in line:
            component = line
    if not component:
        component = f"{PACKAGE}/io.github.juanluci.starling.StarlingActivity"
    return component, resolved.stdout.strip()[-1200:]


def activity_state(report: dict, out: Path) -> dict:
    ok, state = device_state()
    if not ok:
        return {"device": state, "pid": "", "resumed": "", "focus": "", "game_resumed": False}
    pid = adb("shell", "pidof", PACKAGE, timeout=20).stdout.strip()
    activities = adb("shell", "dumpsys", "activity", "activities", timeout=40).stdout
    resumed_lines = [
        line.strip() for line in activities.splitlines()
        if any(key in line for key in ("mResumedActivity", "topResumedActivity",
                                       "ResumedActivity:"))
    ]
    resumed = " | ".join(resumed_lines)[-1000:]
    window = adb("shell", "dumpsys", "window", "windows", timeout=40).stdout
    focus_lines = [
        line.strip() for line in window.splitlines()
        if "mCurrentFocus" in line or "mFocusedApp" in line
    ]
    focus = " | ".join(focus_lines)[-800:]
    return {
        "device": "device",
        "pid": pid,
        "resumed": resumed,
        "focus": focus,
        "game_resumed": GAME_ACTIVITY in resumed and bool(pid),
    }


def classify_window(resumed: str, focus: str) -> str:
    """Which window the emulator screenshot actually shows, from dumpsys (not assumed)."""
    text = f"{resumed} {focus}".lower()
    if "gameactivity" in text:
        return "game"
    if "starlingactivity" in text or "launcheractivity" in text:
        return "launcher"
    if "not responding" in text or "application error" in text or "systemui" in text:
        return "system_dialog"
    return "other"


def launch_and_observe(report: dict, out: Path, timeout: int) -> None:
    if not require_device("before app launch", report, out, "launcher_start_request"):
        return
    adb("logcat", "-c", timeout=30)
    component, resolve_output = resolve_launcher_component()
    report["launch_component"] = {"component": component, "resolve_output": resolve_output}
    # Plain `am start` returns as soon as the launch is requested; the loop below waits for
    # GameActivity to actually be the resumed activity instead of trusting the launch request.
    launch = adb("shell", "am", "start", "-n", component, timeout=30)
    launch_ok = (launch.returncode == 0 and "Error" not in launch.stdout
                 and ("Starting:" in launch.stdout or "Warning:" in launch.stdout))
    report["checks"]["launcher_start_request"] = {
        "status": "PASS" if launch_ok else "FAIL",
        "detail": launch.stdout.strip()[-2000:],
        "component": component,
    }
    started = time.time()
    deadline = started + timeout
    samples = []
    last = activity_state(report, out)
    saw_pid = bool(last["pid"])
    game_started = False
    while time.time() < deadline:
        time.sleep(1)
        last = activity_state(report, out)
        if last["device"] != "device":
            samples.append({"t": round(time.time() - started, 1), "device": last["device"]})
            device_diagnostics("during launch: device lost", report, out)
            break
        if last["pid"]:
            saw_pid = True
        samples.append({
            "t": round(time.time() - started, 1),
            "pid": last["pid"],
            "game_resumed": last["game_resumed"],
            "resumed": last["resumed"][-260:],
        })
        if last["game_resumed"]:
            game_started = True
            break
        if saw_pid and not last["pid"]:
            # The process appeared and exited (crash, or the GPU was refused).
            samples.append({"t": round(time.time() - started, 1),
                            "event": "process_exited_after_start"})
            break
    elapsed = round(time.time() - started, 1)
    report["launch_wait"] = {
        "elapsed_seconds": elapsed,
        "timeout_seconds": timeout,
        "samples": samples[-60:],
        "last": {k: last.get(k) for k in ("pid", "resumed", "focus", "game_resumed")},
    }
    report["checks"]["game_activity_started"] = {
        "status": "PASS" if game_started else "FAIL",
        "detail": (f"{GAME_ACTIVITY} resumed in {elapsed}s"
                   if game_started else
                   f"{GAME_ACTIVITY} was not observed as the resumed activity within "
                   f"{elapsed}s; last resumed: {last.get('resumed', '')[-500:]}"),
    }
    alive = bool(last.get("pid")) if last.get("device") == "device" else False
    report["checks"]["launcher_process_alive"] = {
        "status": "PASS" if alive else "FAIL",
        "detail": last.get("pid") or "No process found for the preview package.",
    }

    context = {
        "resumed_activity": last.get("resumed", ""),
        "window_focus": last.get("focus", ""),
        "window_class": classify_window(last.get("resumed", ""), last.get("focus", "")),
        "process_pid": last.get("pid", ""),
    }
    report["screenshot_context"] = context
    raw = subprocess.run(["adb", "-s", SERIAL, "exec-out", "screencap", "-p"],
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                         timeout=40, check=False)
    screenshot = out / "zenex-launcher.png"
    png_ok = raw.returncode == 0 and raw.stdout.startswith(bytes.fromhex("89504e470d0a1a0a"))
    if png_ok and len(raw.stdout) >= 24:
        width = int.from_bytes(raw.stdout[16:20], "big")
        height = int.from_bytes(raw.stdout[20:24], "big")
        screenshot.write_bytes(raw.stdout)
        report["screenshot"] = {
            "path": str(screenshot.relative_to(out)),
            "kind": "EMULATOR_CAPTURE",
            "bytes": len(raw.stdout),
            "width": width,
            "height": height,
            "context": context,
        }
        report["checks"]["screenshot"] = {
            "status": "PASS",
            "detail": f"{screenshot.name} ({width}x{height}); classified={context['window_class']}; "
                      + (context["resumed_activity"][-180:] or "unknown window"),
        }
    else:
        report["checks"]["screenshot"] = {
            "status": "FAIL",
            "detail": raw.stderr.decode("utf-8", "replace")[-1000:]
                      or "ADB did not return a valid PNG screenshot.",
        }

    logs = adb("logcat", "-d", "-t", "8000", timeout=60)
    logcat_path = out / "logcat.txt"
    logcat_path.write_text(logs.stdout, encoding="utf-8")
    terms = ("fatal exception", "fatal signal", "vulkan", "swiftshader", "no gpu",
             "chosen graphics api", "has died", "sending signal", "screenrecord",
             "starling", "mediarecorder", "screenrecordservice", "screencapture")
    signals = [line for line in logs.stdout.splitlines()
               if any(term in line.lower() for term in terms)]
    (out / "runtime-signals.txt").write_text("\n".join(signals[-800:]), encoding="utf-8")
    report["runtime_signal_lines"] = len(signals)
    report["checks"]["runtime_log_capture"] = {
        "status": "PASS" if logs.returncode == 0 else "FAIL",
        "detail": "Full logcat and filtered signals saved." if logs.returncode == 0
                  else f"adb logcat exited with status {logs.returncode}.",
    }


def write_reports(out: Path, report: dict) -> None:
    external = {
        "schema": "zenex-emulator-external-recording-v1",
        "captured_at": report.get("captured_at"),
        "commit": report.get("commit"),
        "run_id": report.get("run_id"),
        "checks": {k: v for k, v in report.get("checks", {}).items()
                   if k in ("emulator_boot", "boot_ready", "apk_found", "apk_install",
                            "launcher_start_request", "game_activity_started",
                            "launcher_process_alive", "screenshot", "runtime_log_capture",
                            "screen_recording")},
        "external_recording": report.get("external_recording"),
        "overall_smoke": report.get("overall_smoke"),
    }
    (out / "external").mkdir(parents=True, exist_ok=True)
    (out / "external" / "external-report.json").write_text(
        json.dumps(external, ensure_ascii=False, indent=2), encoding="utf-8")
    internal_dir = out / "internal"
    internal_dir.mkdir(parents=True, exist_ok=True)
    internal = {
        "schema": "zenex-internal-recorder-runtime-status-v1",
        "status": "BLOCKED",
        "reason": (
            "The in-app screen recorder must be started from Zenex's Diagnostics page on a "
            "device where the game UI runs, then stopped and its MP4 played back. This CI job "
            "runs a hosted software emulator (TCG + SwiftShader, no accelerated GPU) and was "
            "not given user-owned Minecraft game files or a test world; the game renderer did "
            "not reach a usable frame, so runtime in-app recording could not be exercised here. "
            "The external adb screenrecord MP4 in external/ is a separate path and is not "
            "evidence that the in-app recorder works."
        ),
        "missing_dependencies": [
            "physical Android ARM64 device with a working GPU/Vulkan driver",
            "user-provided Minecraft game files / test world for a recording-during-gameplay test",
        ],
        "apk_structure_check": (
            "Verified separately in the build jobs (verify_apk_recorder.py, uploaded as "
            "zenex-internal-recorder-apk-check-x86_64-<sha> and "
            "zenex-internal-recorder-apk-check-arm64-<sha>); that is packaging evidence only."
        ),
        "runtime_test_required": [
            "start recording from Zenex Diagnostics on Android (video only, then with microphone)",
            "record during gameplay, stop from the UI/notification, confirm a playable MP4 in Movies/Zenex",
            "play the MP4 and confirm picture and audio when the microphone was enabled",
            "deny Android's screen capture dialog and retry; confirm storage-full and interruption errors",
        ],
    }
    (internal_dir / "recorder-status.json").write_text(
        json.dumps(internal, ensure_ascii=False, indent=2), encoding="utf-8")
    report["internal_screen_recorder"] = internal
    report["gameplay_world"] = {"status": "BLOCKED", "detail": report.get("gameplay_reason")}
    text = json.dumps(report, ensure_ascii=False, indent=2)
    (out / "evidence.json").write_text(text, encoding="utf-8")


def main() -> int:
    global SERIAL
    parser = argparse.ArgumentParser()
    parser.add_argument("--apk-dir", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--serial", default=os.getenv("ANDROID_SERIAL", "emulator-5554"))
    parser.add_argument("--launch-timeout", type=int, default=150)
    parser.add_argument("--boot-timeout", type=int, default=240)
    parser.add_argument("--emulator-log", type=Path,
                        help="Emulator boot log to quote if the device disappears.")
    parser.add_argument("--defer-recording-finalize", action="store_true",
                        help="Keep the emulator recording alive for the following Gemini step.")
    args = parser.parse_args()
    SERIAL = args.serial
    apk_dir, out = Path(args.apk_dir), Path(args.out)
    (out / "external").mkdir(parents=True, exist_ok=True)
    report: dict = {
        "schema": "zenex-android-lab-evidence-v1",
        "evidence_kind": "EMULATOR_CAPTURE",
        "client": "Zenex",
        "package": PACKAGE,
        "serial": SERIAL,
        "captured_at": datetime.now(timezone.utc).isoformat(),
        "commit": os.getenv("GITHUB_SHA"),
        "run_id": os.getenv("GITHUB_RUN_ID"),
        "checks": {},
        "gameplay_status": "BLOCKED",
        "gameplay_reason": "No user-owned Minecraft game files or prepared test world are provided to this CI job.",
    }
    report["checks"]["internal_screen_recorder"] = {
        "status": "BLOCKED",
        "detail": "Runtime in-app recording test requires a physical Android device; only the "
                  "APK structure check runs here.",
    }
    apks = sorted(p for p in apk_dir.glob("starling-preview-*.apk") if p.is_file())
    if len(apks) != 1:
        report["checks"]["apk_found"] = {
            "status": "FAIL",
            "detail": f"Expected exactly one signed Starling Preview APK in {apk_dir}; found {[p.name for p in apks]}",
        }
        write_reports(out, report)
        return 1
    apk = apks[0]
    report["apk"] = {"name": apk.name, "sha256": sha256(apk), "bytes": apk.stat().st_size}
    report["checks"]["apk_found"] = {"status": "PASS", "detail": apk.name}

    if not require_device("start of capture", report, out, "emulator_boot"):
        write_reports(out, report)
        return 1
    device_diagnostics("start of capture", report, out)
    boot_ok = wait_for_boot(report, out, timeout=args.boot_timeout)
    if not boot_ok:
        if args.emulator_log and args.emulator_log.is_file():
            report["emulator_log_tail"] = args.emulator_log.read_text(
                encoding="utf-8", errors="replace")[-4000:]
        write_reports(out, report)
        return 1

    # Keep a smaller logical viewport for cheaper screenshots; emulator evidence only.
    size = adb("shell", "wm", "size", "720x1280", timeout=30)
    density = adb("shell", "wm", "density", "280", timeout=30)
    report["display_profile"] = {
        "requested_size": "720x1280",
        "requested_density_dpi": 280,
        "size_output": size.stdout.strip(),
        "density_output": density.stdout.strip(),
    }
    report["checks"]["display_profile"] = {
        "status": "PASS" if size.returncode == 0 and density.returncode == 0 else "WARN",
    }

    if not require_device("before APK install", report, out, "apk_install"):
        write_reports(out, report)
        return 1
    install = adb("install", "--no-streaming", "-r", str(apk), timeout=600)
    install_output = install.stdout
    install_ok = install.returncode == 0 and "Success" in install_output
    (out / "install-output.txt").write_text(install_output, encoding="utf-8")
    report["checks"]["apk_install"] = {
        "status": "PASS" if install_ok else "FAIL",
        "detail": install_output[-3000:],
        "method": "adb install --no-streaming -r",
    }
    if not install_ok:
        device_diagnostics("after failed install", report, out)
        for label, command in (
            ("data_partition", ("shell", "df", "-h", "/data")),
            ("installd", ("shell", "getprop", "init.svc.installd")),
            ("system_server", ("shell", "pidof", "system_server")),
        ):
            result = adb(*command, timeout=25)
            report.setdefault("install_diagnostics", {})[label] = result.stdout[-1500:]
        write_reports(out, report)
        return 1

    if not require_device("before screenrecord", report, out, "screen_recording"):
        write_reports(out, report)
        return 1
    recorder = ExternalScreenRecord(out / "external", "/sdcard/zenex-session.mp4")
    started = recorder.start(report)
    if started:
        report["checks"]["screen_recording"] = {
            "status": "RECORDING", "detail": f"screenrecord pid {recorder.pid}"}
    else:
        report["checks"]["screen_recording"] = {
            "status": "FAIL",
            "detail": recorder.result.get("detail", "screenrecord failed to start"),
        }
        report["external_recording"] = recorder.result

    deferred = False
    try:
        launch_and_observe(report, out, args.launch_timeout)
        if started and recorder.pid is not None:
            alive, detail = recorder._alive()
            report["external_recording_alive_after_launch"] = {
                "alive": alive, "detail": detail,
                "adb_shell_poll": recorder.proc.poll() if recorder.proc else None,
            }
    except Exception as exc:  # noqa: BLE001 - keep evidence on unexpected failures
        report["capture_error"] = f"{type(exc).__name__}: {exc}"
        report["capture_traceback"] = traceback.format_exc()[-4000:]
    finally:
        if started and recorder.pid is not None and args.defer_recording_finalize:
            control = {
                "serial": SERIAL,
                "device_path": recorder.device_path,
                "recorder_pid": recorder.pid,
                "started_at": recorder.started_at,
                "max_duration_seconds": recorder.max_duration,
            }
            (out / "recording-control.json").write_text(
                json.dumps(control, indent=2), encoding="utf-8")
            recorder.result.update({"status": "DEFERRED",
                                    "max_duration_seconds": recorder.max_duration})
            recorder.deferred = True
            report["external_recording"] = recorder.result
            report["checks"]["screen_recording"] = {"status": "DEFERRED"}
            deferred = True
        else:
            recorder.finish(report, out)

    write_reports(out, report)

    required = ("apk_found", "emulator_boot", "boot_ready", "apk_install",
                "launcher_start_request", "game_activity_started", "launcher_process_alive",
                "screenshot", "runtime_log_capture", "screen_recording")
    passed_recording = report["checks"].get("screen_recording", {}).get("status") in (
        "PASS", "DEFERRED")
    report["overall_smoke"] = "PASS" if passed_recording and all(
        report["checks"].get(key, {}).get("status") == "PASS" for key in required
    ) else "FAIL"
    write_reports(out, report)
    summary = {
        "overall_smoke": report["overall_smoke"],
        "checks": {key: report["checks"].get(key, {}).get("status") for key in required},
    }
    print(json.dumps(summary, indent=2))
    return 0 if report["overall_smoke"] == "PASS" else 1


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:  # noqa: BLE001
        print(f"Zenex emulator capture failed: {exc}", file=sys.stderr)
        traceback.print_exc()
        raise
