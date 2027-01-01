#!/usr/bin/env python3
"""Static check that a built Zenex APK carries the in-app screen recorder wiring.

This is packaging evidence only, not a runtime recording test: it checks the merged manifest for
ScreenRecordService with the mediaProjection + microphone foreground service types and their
permissions, the DEX string pool for the Java entry points the game calls, and the native library
for the JNI method names Rust passes to StarlingActivity. Runtime start/stop, the consent dialog,
playback and audio are verified on an Android device from Zenex's Diagnostics page.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

# android.content.pm.ServiceInfo
FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION = 0x20
FOREGROUND_SERVICE_TYPE_MICROPHONE = 0x80
JNI_METHODS = (b"startScreenRecording", b"stopScreenRecording", b"screenRecordingStatus")


def find_aapt2() -> str | None:
    direct = shutil.which("aapt2")
    if direct:
        return direct
    roots = [os.environ.get("ANDROID_HOME"), os.environ.get("ANDROID_SDK_ROOT")]
    for root in filter(None, roots):
        build_tools = Path(root) / "build-tools"
        if not build_tools.is_dir():
            continue
        for version in sorted(build_tools.iterdir(), reverse=True):
            candidate = version / "aapt2"
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return str(candidate)
    return None


def attr_int(block: str, name: str) -> int | None:
    match = re.search(
        rf"{name}[^=\n]*=\s*(?:\(type 0x[0-9a-fA-F]+\))?"
        r"(0x[0-9a-fA-F]+|\d+|true|false)", block)
    if not match:
        return None
    value = match.group(1)
    if value == "true":
        return 1
    if value == "false":
        return 0
    try:
        return int(value, 0)
    except ValueError:
        return None


def service_block(manifest_text: str, class_name: str = "ScreenRecordService") -> str:
    lines = manifest_text.splitlines()
    for index, line in enumerate(lines):
        if class_name not in line:
            continue
        start = index
        while start >= 0 and not re.match(r"^\s*E:\s*service\b", lines[start]):
            start -= 1
        if start < 0:
            continue
        base_indent = len(lines[start]) - len(lines[start].lstrip())
        end = start + 1
        while end < len(lines):
            text = lines[end]
            if text.strip():
                indent = len(text) - len(text.lstrip())
                if indent <= base_indent:
                    break
            end += 1
        return "\n".join(lines[start:end])
    return ""


def service_exported_false(block: str) -> bool:
    """Whether the service is not exported: explicit false, or the compiled default with no
    intent filters (aapt2 omits android:exported=false when it equals the default)."""
    if not block:
        return False
    exported = attr_int(block, "android:exported")
    if exported is not None:
        return exported == 0
    return not re.search(r"^\s*E:\s*intent-filter\b", block, re.M)


def self_test() -> int:
    sample = """\
  E: manifest (line=2)
    E: application (line=40)
      E: service (line=120)
        A: android:name(0x01010003)="io.github.juanluci.starling.ScreenRecordService" (Raw: "io.github.juanluci.starling.ScreenRecordService")
        A: android:exported(0x01010010)=(type 0x12)0x0
        A: android:foregroundServiceType(0x01010599)=(type 0x11)0xa0
      E: service (line=140)
        A: android:name(0x01010003)="io.github.juanluci.starling.OtherService" (Raw: "OtherService")
"""
    block = service_block(sample)
    assert "ScreenRecordService" in block and "OtherService" not in block, block
    assert attr_int(block, "android:exported") == 0
    flags = attr_int(block, "foregroundServiceType")
    assert flags is not None and flags & FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
    assert flags & FOREGROUND_SERVICE_TYPE_MICROPHONE
    assert service_exported_false(block)
    bad = sample.replace("0xa0", "0x20").replace(
        "A: android:exported(0x01010010)=(type 0x12)0x0",
        "A: android:exported(0x01010010)=(type 0x12)0x1", 1)
    bad_block = service_block(bad)
    assert attr_int(bad_block, "android:exported") == 1
    assert not service_exported_false(bad_block)
    assert not (attr_int(bad_block, "foregroundServiceType") & FOREGROUND_SERVICE_TYPE_MICROPHONE)
    # aapt2 omits android:exported=false (the default) when the service has no intent filters.
    omitted = sample.replace(
        '        A: android:exported(0x01010010)=(type 0x12)0x0\n', "", 1)
    omitted_block = service_block(omitted)
    assert attr_int(omitted_block, "android:exported") is None
    assert service_exported_false(omitted_block)
    with_filter = omitted.replace(
        "      E: service (line=140)\n",
        "        E: intent-filter (line=139)\n"
        '          A: android:name(0x01010003)="android.intent.action.MAIN"\n'
        "      E: service (line=140)\n", 1)
    with_filter_block = service_block(with_filter)
    assert "intent-filter" in with_filter_block and "OtherService" not in with_filter_block
    assert not service_exported_false(with_filter_block)
    print(json.dumps({"self_test": "PASS"}, indent=2))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--apk", type=Path)
    parser.add_argument("--json-out", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if not args.apk:
        parser.error("--apk is required (or use --self-test)")

    report: dict = {
        "schema": "zenex-apk-internal-recorder-check-v1",
        "scope": "static_apk_packaging_check_not_runtime_recording_test",
        "apk": args.apk.name,
        "apk_bytes": args.apk.stat().st_size if args.apk.is_file() else 0,
        "checks": {},
        "errors": [],
    }

    def check(name: str, condition: bool, detail: str) -> None:
        report["checks"][name] = {"ok": bool(condition), "detail": detail}
        if not condition:
            report["errors"].append(f"{name}: {detail}")

    if not args.apk.is_file():
        check("apk_exists", False, f"missing APK: {args.apk}")
        return finish(report, args.json_out)

    aapt2 = find_aapt2()
    manifest_text = ""
    manifest_ok = False
    if not aapt2:
        check("aapt2", False, "aapt2 not found on PATH or under ANDROID_HOME/build-tools")
    else:
        dump = subprocess.run([aapt2, "dump", "xmltree", "--file", "AndroidManifest.xml",
                               str(args.apk)], text=True, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, timeout=120, check=False)
        manifest_text = dump.stdout
        manifest_ok = dump.returncode == 0
        check("manifest_dump", manifest_ok, dump.stdout[-800:] if not manifest_ok
              else "AndroidManifest.xml dumped with aapt2")

    if manifest_ok:
        for key, permission in (
            ("permission_media_projection",
             "android.permission.FOREGROUND_SERVICE_MEDIA_PROJECTION"),
            ("permission_microphone", "android.permission.FOREGROUND_SERVICE_MICROPHONE"),
            ("permission_foreground_service", "android.permission.FOREGROUND_SERVICE"),
            ("permission_record_audio", "android.permission.RECORD_AUDIO"),
            ("permission_post_notifications", "android.permission.POST_NOTIFICATIONS"),
        ):
            check(key, permission in manifest_text, f"manifest declares {permission}")

        block = service_block(manifest_text)
        check("service_screen_record", bool(block) and "ScreenRecordService" in block,
              "manifest declares ScreenRecordService" if block
              else "ScreenRecordService service block not found")
        exported = attr_int(block, "android:exported") if block else None
        has_intent_filter = bool(
            re.search(r"^\s*E:\s*intent-filter\b", block, re.M)) if block else False
        check("service_exported_false", service_exported_false(block),
              f"android:exported={exported!r}, intent-filter={has_intent_filter} "
              "(must be explicit false, or omitted default false without intent filters)")
        flags = attr_int(block, "foregroundServiceType") if block else None
        check("service_type_media_projection",
              flags is not None and bool(flags & FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION),
              f"foregroundServiceType={flags!r} must include mediaProjection (0x20)")
        check("service_type_microphone",
              flags is not None and bool(flags & FOREGROUND_SERVICE_TYPE_MICROPHONE),
              f"foregroundServiceType={flags!r} must include microphone (0x80)")

    dex_strings = b""
    dex_entries: list[str] = []
    native_hits: dict[str, list[str]] = {}
    so_entries: list[str] = []
    try:
        with zipfile.ZipFile(args.apk) as archive:
            for name in archive.namelist():
                if re.fullmatch(r"classes\d*\.dex", name):
                    dex_entries.append(name)
                    dex_strings += archive.read(name)
                elif name.startswith("lib/") and name.endswith(".so"):
                    so_entries.append(name)
                    data = archive.read(name)
                    native_hits[name] = [m.decode() for m in JNI_METHODS if m in data]
    except zipfile.BadZipFile as exc:
        check("apk_zip", False, f"not a valid APK/ZIP archive: {exc}")
        return finish(report, args.json_out)

    check("dex_entries", bool(dex_entries), f"found {dex_entries}")
    for name, needle in (
        ("dex_screen_record_service", b"ScreenRecordService"),
        ("dex_start_method", b"startScreenRecording"),
        ("dex_stop_method", b"stopScreenRecording"),
        ("dex_status_method", b"screenRecordingStatus"),
        ("dex_service_action", b"SCREEN_RECORD_START"),
        ("dex_service_stop_action", b"SCREEN_RECORD_STOP"),
        ("dex_media_projection", b"MediaProjection"),
        ("dex_media_recorder", b"MediaRecorder"),
        ("dex_media_store", b"MediaStore"),
        ("dex_media_store_folder", b"Zenex"),
        ("dex_status_saved_path", b"savedPath"),
    ):
        check(name, needle in dex_strings,
              f"DEX contains {needle.decode('ascii', 'replace')}")

    check("native_libs_present", bool(so_entries), f"found {len(so_entries)} native libraries")
    report["native_jni_hits"] = native_hits
    linked = [name for name, hits in native_hits.items() if len(hits) == len(JNI_METHODS)]
    check("native_jni_bridge", bool(linked),
          f"native library with all JNI method names: {linked}" if linked else
          "no native library references start/stop/screenRecordingStatus "
          f"(hits: {native_hits})")

    report["valid"] = all(item["ok"] for item in report["checks"].values()) and not report["errors"]
    return finish(report, args.json_out)


def finish(report: dict, json_out: Path | None) -> int:
    report.setdefault("valid", False)
    if "native_jni_hits" not in report:
        report["native_jni_hits"] = {}
    text = json.dumps(report, ensure_ascii=False, indent=2)
    if json_out:
        json_out.parent.mkdir(parents=True, exist_ok=True)
        json_out.write_text(text + "\n", encoding="utf-8")
    print(text)
    return 0 if report.get("valid") else 1


if __name__ == "__main__":
    sys.exit(main())
