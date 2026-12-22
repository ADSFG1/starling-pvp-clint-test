#!/usr/bin/env python3
"""Read-only Gemini API3 diagnosis for failed Zenex emulator runs."""
from __future__ import annotations

import argparse
import json
import hashlib
import os
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

API_ROOT = "https://generativelanguage.googleapis.com/v1beta"
PREFERRED = ("gemini-3.1-flash-lite", "gemini-2.5-flash-lite",
             "gemini-2.5-flash", "gemini-2.0-flash-lite", "gemini-2.0-flash")


def request_json(url: str, *, key: str, body: dict | None = None) -> dict:
    data = None if body is None else json.dumps(body).encode("utf-8")
    headers = {"Accept": "application/json"}
    if body is not None:
        headers.update({"Content-Type": "application/json", "x-goog-api-key": key})
    req = urllib.request.Request(url, data=data, headers=headers)
    with urllib.request.urlopen(req, timeout=90) as response:
        return json.loads(response.read().decode("utf-8"))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    parser.add_argument("--workflow", required=True)
    args = parser.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    report_path = out / "gemini-api3-failure-analysis.md"
    key = os.getenv("GEMINI_API_KEY3", "").strip()
    if not key:
        report_path.write_text("Gemini API3 analysis blocked: GEMINI_API_KEY3 was not available to this run.\n",
                               encoding="utf-8")
        return 0

    evidence = {}
    evidence_hashes = {}
    for name in ("emulator-boot.log", "emulator-boot-logcat.txt"):
        path = out / name
        if path.is_file():
            raw = path.read_bytes()
            evidence[name] = raw.decode("utf-8", errors="replace")[-45000:]
            evidence_hashes[name] = hashlib.sha256(raw).hexdigest()
        else:
            evidence[name] = "NOT CAPTURED"
            evidence_hashes[name] = "NOT CAPTURED"
    workflow_path = Path(args.workflow)
    workflow = workflow_path.read_text(encoding="utf-8", errors="replace")
    start = workflow.find("Boot Android emulator and capture a real runtime smoke test")
    end = workflow.find("Gemini visual exploration", start)
    workflow_excerpt = workflow[max(0, start - 300):end if end > start else len(workflow)]
    prompt = (
        "You are an independent Android emulator / GitHub Actions failure analyst for Zenex. "
        "Analyze the evidence below only. Do not edit, generate patches, commit, push, or request write access. "
        "Return a concise Markdown report with: (1) confirmed observations with exact supporting log lines, "
        "(2) most likely root cause ranked by confidence, (3) alternative hypotheses, "
        "(4) minimal safe next experiment, (5) what evidence is still missing. "
        "Clearly distinguish facts from hypotheses. Do not claim Android booted unless sys.boot_completed=1 "
        "is evidenced. The APK build succeeded, ADB eventually listed the emulator as device, and the boot "
        "check failed. Consider unbounded waits, TCG software acceleration, first-boot dexopt and timeouts. "
        "Do not treat ordinary warnings as fatal without evidence.\n\n"
        f"Run ID: {os.getenv('GITHUB_RUN_ID','unknown')}\nCommit: {os.getenv('GITHUB_SHA','unknown')}\n"\n        f"Evidence SHA256: {json.dumps(evidence_hashes, sort_keys=True)}\n\n"
        "WORKFLOW EXCERPT:\n" + workflow_excerpt[-18000:] +
        "\n\nEMULATOR BOOT LOG:\n" + evidence["emulator-boot.log"] +
        "\n\nANDROID LOGCAT:\n" + evidence["emulator-boot-logcat.txt"]
    )
    try:
        model_payload = request_json(API_ROOT + "/models?" + urllib.parse.urlencode({"key": key}), key=key)
        available = []
        for item in model_payload.get("models", []):
            name = item.get("name", "").removeprefix("models/")
            if "generateContent" in item.get("supportedGenerationMethods", []) and "gemini" in name.lower():
                available.append(name)
        model = next((candidate for candidate in PREFERRED if candidate in available),
                     next((candidate for candidate in available if "flash" in candidate.lower()),
                          available[0] if available else None))
        if not model:
            raise RuntimeError("No Gemini model with generateContent was listed for API3.")
        body = {
            "contents": [{"role": "user", "parts": [{"text": prompt}]}],
            "generationConfig": {"temperature": 0.1, "maxOutputTokens": 1800}
        }
        result = request_json(
            API_ROOT + "/models/" + urllib.parse.quote(model, safe="-._") + ":generateContent",
            key=key, body=body
        )
        text = "\n".join(part.get("text", "") for part in
                         result["candidates"][0]["content"].get("parts", [])).strip()
        if not text:
            raise RuntimeError("Gemini returned an empty analysis.")
        report_path.write_text(
            f"# Gemini API3 read-only failure analysis\n\nModel: {model}\n"
            f"Run: {os.getenv('GITHUB_RUN_ID','unknown')}\nCommit: {os.getenv('GITHUB_SHA','unknown')}\n"\n            f"Evidence SHA256: {json.dumps(evidence_hashes, sort_keys=True)}\n\n{text}\n",
            encoding="utf-8"
        )
        print(f"Gemini API3 analysis saved: {report_path.name} (model: {model})")
    except (urllib.error.URLError, urllib.error.HTTPError, TimeoutError, KeyError,
            IndexError, TypeError, json.JSONDecodeError, RuntimeError) as exc:
        # Never print credentials or request URLs containing credentials.
        report_path.write_text(
            "# Gemini API3 read-only failure analysis\n\n"
            "Analysis could not be completed.\n\n"
            f"Failure type: {type(exc).__name__}\nDetail: {str(exc)[:700]}\n",
            encoding="utf-8"
        )
        print(f"Gemini API3 analysis unavailable: {type(exc).__name__}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
