#!/usr/bin/env python3
"""Validate a recorded MP4 by fully decoding it with ffprobe/ffmpeg.

Used by both recording paths: the external emulator recording (adb screenrecord) and the in-app
screen recorder (MediaProjection/MediaRecorder). A file only passes when the container is MP4,
the video stream is H.264 (even dimensions), the duration and frame count are real, ffmpeg decodes
every packet without an error, and (when required) an AAC audio stream exists and the image
actually changed across sampled frames. An `ftyp` header alone is never enough.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

DEFAULT_MIN_BYTES = 1024


def _run(args: list[str], *, timeout: int = 180) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout,
                          check=False)


def _motion(path: Path, duration: float) -> dict:
    """Sample one frame per second as 64x64 grayscale and measure how much they differ."""
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        return {"ok": False, "error": "ffmpeg not found"}
    try:
        result = _run([
            ffmpeg, "-v", "error", "-nostdin", "-i", str(path),
            "-vf", "fps=1,scale=64:64,format=gray", "-f", "rawvideo", "-",
        ], timeout=120)
    except subprocess.TimeoutExpired:
        return {"ok": False, "error": "motion sampling timed out"}
    frame_size = 64 * 64
    data = result.stdout
    frames = [data[i:i + frame_size] for i in range(0, len(data) - frame_size + 1, frame_size)]
    if result.returncode != 0 or not frames:
        return {
            "ok": False,
            "error": (result.stderr.decode("utf-8", "replace").strip()[-1200:]
                      or "no frames sampled"),
            "frames_sampled": len(frames),
        }
    digests = {hashlib.sha1(frame).hexdigest() for frame in frames}
    max_diff = 0.0
    for a, b in zip(frames, frames[1:]):
        total = sum(abs(x - y) for x, y in zip(a, b)) / frame_size
        max_diff = max(max_diff, total)
    changed = len(digests) > 1 or max_diff > 0.5
    return {
        "ok": True,
        "frames_sampled": len(frames),
        "distinct_frames": len(digests),
        "max_mean_abs_diff": round(max_diff, 3),
        "changed": changed,
        "duration_seconds": round(duration, 3),
    }


def verify_mp4(
    path: Path | str,
    *,
    min_duration: float = 0.5,
    min_frames: int = 1,
    min_bytes: int = DEFAULT_MIN_BYTES,
    require_audio: bool = False,
    require_motion: bool = False,
    allowed_video_codecs: tuple[str, ...] = ("h264",),
) -> dict:
    path = Path(path)
    report: dict = {
        "schema": "zenex-mp4-validation-v1",
        "file": path.name,
        "path": str(path),
        "valid": False,
        "checks": {},
        "errors": [],
    }
    checks = report["checks"]

    def fail(name: str, detail: str) -> None:
        checks[name] = {"ok": False, "detail": detail}
        report["errors"].append(f"{name}: {detail}")

    def ok(name: str, detail: str = "") -> None:
        checks[name] = {"ok": True, **({"detail": detail} if detail else {})}

    if not path.is_file():
        fail("exists", f"missing file: {path}")
        return report
    size = path.stat().st_size
    report["bytes"] = size
    report["sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
    if size < min_bytes:
        fail("size", f"{size} bytes is below the {min_bytes}-byte minimum")
        return report
    ok("size", f"{size} bytes")

    ffprobe = shutil.which("ffprobe")
    ffmpeg = shutil.which("ffmpeg")
    if not ffprobe or not ffmpeg:
        fail("tools", "ffprobe and ffmpeg are required on PATH")
        return report

    try:
        probe = _run([
            ffprobe, "-v", "error", "-print_format", "json",
            "-show_format", "-show_streams", "-count_frames", str(path),
        ], timeout=120)
    except subprocess.TimeoutExpired:
        fail("ffprobe", "ffprobe timed out")
        return report
    if probe.returncode != 0:
        fail("ffprobe", probe.stderr.decode("utf-8", "replace").strip()[-1500:]
             or f"ffprobe exited {probe.returncode}")
        return report
    try:
        info = json.loads(probe.stdout.decode("utf-8", "replace"))
    except json.JSONDecodeError as exc:
        fail("ffprobe", f"invalid ffprobe JSON: {exc}")
        return report

    fmt = info.get("format", {})
    streams = info.get("streams", [])
    video = next((s for s in streams if s.get("codec_type") == "video"), None)
    audio = next((s for s in streams if s.get("codec_type") == "audio"), None)
    report["format"] = {
        "format_name": fmt.get("format_name"),
        "duration": fmt.get("duration"),
        "size": fmt.get("size"),
        "bit_rate": fmt.get("bit_rate"),
    }
    format_names = (fmt.get("format_name") or "").split(",")
    if "mp4" in format_names or "mov" in format_names:
        ok("container", fmt.get("format_name", ""))
    else:
        fail("container", f"not an MP4 container: {fmt.get('format_name')!r}")

    if not video:
        fail("video_stream", "no video stream")
        return report
    codec = video.get("codec_name")
    width = int(video.get("width") or 0)
    height = int(video.get("height") or 0)
    report["video"] = {
        "codec": codec,
        "profile": video.get("profile"),
        "width": width,
        "height": height,
        "pix_fmt": video.get("pix_fmt"),
        "avg_frame_rate": video.get("avg_frame_rate"),
        "r_frame_rate": video.get("r_frame_rate"),
        "nb_read_frames": video.get("nb_read_frames"),
        "duration": video.get("duration"),
    }
    if codec in allowed_video_codecs:
        ok("video_codec", codec)
    else:
        fail("video_codec", f"expected {allowed_video_codecs}, found {codec!r}")
    if width >= 2 and height >= 2 and width % 2 == 0 and height % 2 == 0:
        ok("video_dimensions", f"{width}x{height}")
    else:
        fail("video_dimensions", f"invalid/odd video size {width}x{height}")

    try:
        duration = float(fmt.get("duration") or video.get("duration") or 0.0)
    except (TypeError, ValueError):
        duration = 0.0
    report["duration_seconds"] = round(duration, 3)
    if duration >= min_duration:
        ok("duration", f"{duration:.3f}s >= {min_duration}s")
    else:
        fail("duration", f"{duration:.3f}s is below the {min_duration}s minimum")

    try:
        frames = int(video.get("nb_read_frames") or video.get("nb_frames") or 0)
    except (TypeError, ValueError):
        frames = 0
    report["frames"] = frames
    if frames >= min_frames:
        ok("frames", f"{frames} decoded frames")
    else:
        fail("frames", f"{frames} decoded frames is below the {min_frames} minimum")

    if audio:
        report["audio"] = {
            "codec": audio.get("codec_name"),
            "channels": audio.get("channels"),
            "sample_rate": audio.get("sample_rate"),
            "duration": audio.get("duration"),
        }
        if audio.get("codec_name") == "aac" and int(audio.get("channels") or 0) >= 1:
            ok("audio_stream", f"aac {audio.get('channels')}ch {audio.get('sample_rate')}Hz")
        elif require_audio:
            fail("audio_stream", f"audio stream is not usable AAC: {audio.get('codec_name')!r}")
        else:
            ok("audio_stream", f"present ({audio.get('codec_name')})")
    elif require_audio:
        fail("audio_stream", "audio was required but the MP4 has no audio stream")
    else:
        ok("audio_stream", "no audio (not required)")

    try:
        decode = _run([
            ffmpeg, "-v", "error", "-xerror", "-nostdin", "-i", str(path),
            "-map", "0:v:0", "-map", "0:a?", "-f", "null", "-",
        ], timeout=180)
        stderr = decode.stderr.decode("utf-8", "replace").strip()
    except subprocess.TimeoutExpired:
        fail("full_decode", "ffmpeg decode timed out")
        return report
    report["decode_log_tail"] = stderr[-1500:]
    if decode.returncode == 0 and not stderr:
        ok("full_decode", "all packets decoded without errors")
    else:
        fail("full_decode", f"ffmpeg exit {decode.returncode}: {stderr[-1200:] or 'decode error'}")

    motion = _motion(path, duration)
    report["motion"] = motion
    if not motion.get("ok"):
        fail("motion_sample", str(motion.get("error", "sampling failed")))
    elif require_motion and motion["frames_sampled"] >= 2 and not motion["changed"]:
        fail("motion", f"sampled frames never changed (max diff {motion['max_mean_abs_diff']})")
    elif require_motion and motion["frames_sampled"] < 2:
        fail("motion", f"only {motion['frames_sampled']} frame(s) sampled; cannot prove motion")
    else:
        ok("motion", f"{motion['distinct_frames']} distinct of {motion['frames_sampled']} sampled")

    report["valid"] = all(item.get("ok") for item in checks.values()) and not report["errors"]
    return report


def self_test() -> int:
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("self-test: ffmpeg not found", file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory(prefix="zenex-mp4-selftest-") as tmp:
        folder = Path(tmp)
        good = folder / "good.mp4"
        made = _run([
            ffmpeg, "-v", "error", "-y", "-f", "lavfi", "-i",
            "testsrc=size=320x240:rate=15", "-t", "2.5", "-c:v", "libx264",
            "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(good),
        ], timeout=120)
        if made.returncode != 0 or not good.is_file():
            print("self-test: could not synthesize a test MP4 with libx264: "
                  + made.stderr.decode("utf-8", "replace")[-800:], file=sys.stderr)
            return 2
        good_report = verify_mp4(good, min_duration=1.5, min_frames=10, require_motion=True)
        assert good_report["valid"], f"valid test MP4 rejected: {good_report['errors']}"
        # A valid video-only file must fail when audio is required.
        audio_report = verify_mp4(good, min_duration=1.0, min_frames=5, require_audio=True)
        assert not audio_report["valid"], "video-only MP4 passed --require-audio"
        assert any("audio_stream" in e for e in audio_report["errors"])
        # A truncated file keeps its ftyp header and size but must fail full decode.
        broken = folder / "broken.mp4"
        broken.write_bytes(good.read_bytes()[: good.stat().st_size // 3])
        broken_report = verify_mp4(broken, min_duration=0.1, min_frames=1)
        assert not broken_report["valid"], "truncated MP4 passed validation"
        print(json.dumps({
            "self_test": "PASS",
            "good": {"valid": good_report["valid"], "duration": good_report["duration_seconds"],
                     "frames": good_report["frames"],
                     "motion": good_report["motion"].get("changed")},
            "truncated_rejected": not broken_report["valid"],
            "missing_audio_rejected": not audio_report["valid"],
        }, indent=2))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true",
                        help="Synthesize valid/invalid MP4s with ffmpeg and check the validator.")
    parser.add_argument("--input", type=Path)
    parser.add_argument("--json-out", type=Path)
    parser.add_argument("--min-duration", type=float, default=0.5)
    parser.add_argument("--min-frames", type=int, default=1)
    parser.add_argument("--require-audio", action="store_true")
    parser.add_argument("--require-motion", action="store_true")
    parser.add_argument("--allow-hevc", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if not args.input:
        parser.error("--input is required (or use --self-test)")
    codecs = ("h264", "hevc") if args.allow_hevc else ("h264",)
    report = verify_mp4(
        args.input,
        min_duration=args.min_duration,
        min_frames=args.min_frames,
        require_audio=args.require_audio,
        require_motion=args.require_motion,
        allowed_video_codecs=codecs,
    )
    text = json.dumps(report, ensure_ascii=False, indent=2)
    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(text + "\n", encoding="utf-8")
    print(text)
    return 0 if report["valid"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
