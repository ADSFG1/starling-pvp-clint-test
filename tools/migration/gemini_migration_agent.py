#!/usr/bin/env python3
"""Review-only Gemini agent: proposes patches; never edits the checkout."""
from __future__ import annotations
import argparse, json, os, subprocess, sys, time, urllib.error, urllib.request
from pathlib import Path

OUT = Path("target/gemini-migration-review")
MODEL = "gemini-3.5-flash-lite"
API = "https://generativelanguage.googleapis.com/v1beta/models"
ALLOW = (".github/workflows/", "crates/", "packaging/android/", "tools/", "docs/", "Cargo.toml", "Cargo.lock")
SYSTEM = """Act as a senior Rust and Android migration reviewer. Compare BASE (fork baseline),
PREVIEW (user changes) and UPSTREAM (official Starling 0.9.3). Adapt only intentional Preview
changes onto UPSTREAM while preserving upstream behavior.

Requirements: keep Preview package identity io.github.juanluci.starling.preview; preserve Classic UI
and optional New UI Beta; preserve the persisted circular HSV color picker and independent saved
HUD/PvP colors; preserve PvP hitbox white normally and red only for a nearby hittable entity within
reach, never through walls; review PvP orb lifecycle; retain Fullbright naming and old-settings
compatibility; retain downloader resume and hash verification where valid. Do not reintroduce
removed features or discard user changes.

Return JSON only with keys summary, findings, patches, manual_checks. Each patch has path, reason,
unified_diff. Diffs must apply to the supplied UPSTREAM file exactly. If upstream file is absent,
report a manual port task, do not invent a file. Do not modify workflows, secrets, signing files,
package identity or version metadata unless evidence proves necessity. Never claim tests ran.
No credentials are supplied. This is review-only: do not assume patches are applied.
"""

def git(*args):
    p = subprocess.run(["git", *args], text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if p.returncode:
        raise RuntimeError(p.stderr.strip() or "git command failed")
    return p.stdout

def show(ref, path):
    p = subprocess.run(["git", "show", f"{ref}:{path}"], text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return p.stdout if p.returncode == 0 else None

def upstream_candidates(path):
    candidates = [path]
    replacements = (
        ("crates/horizon-client-render/src/options_ui/draw.rs", "crates/sunrise-client-render/src/options_ui_draw.rs"),
        ("crates/horizon-client-render/src/options_ui/layout.rs", "crates/sunrise-client-render/src/options_ui_layout.rs"),
        ("crates/horizon-client-render/src/options_ui/wheel.rs", "crates/sunrise-client-render/src/options_ui_wheel.rs"),
        ("crates/horizon-client/src/game/interface/", "crates/sunrise-client-gameplay/src/game/interface/"),
        ("crates/horizon-client/src/game/entities/", "crates/sunrise-client-gameplay/src/game/entities/"),
        ("crates/horizon-client-render/", "crates/sunrise-client-render/"),
        ("crates/horizon-client/", "crates/sunrise-client/"),
        ("crates/horizon-client-core/", "crates/sunrise-client-lib/"),
        ("crates/horizon-core/", "crates/sunrise-core/"),
        ("crates/horizon-game/", "crates/sunrise-game/"),
        ("crates/horizon-", "crates/sunrise-"),
        ("/assets/horizon/", "/assets/sunrise/"),
    )
    for old, new in replacements:
        if old in path:
            candidate = path.replace(old, new, 1)
            if candidate not in candidates:
                candidates.append(candidate)
    return candidates

def request(model, prompt):
    key = os.environ.get("GEMINI_API_KEY")
    if not key:
        raise RuntimeError("GEMINI_API_KEY is missing.")
    body = {"contents":[{"role":"user","parts":[{"text":SYSTEM + "\n\n" + prompt}]}],
            "generationConfig":{"responseMimeType":"application/json","maxOutputTokens":32768}}
    req = urllib.request.Request(f"{API}/{model}:generateContent", data=json.dumps(body).encode(),
        headers={"Content-Type":"application/json","x-goog-api-key":key}, method="POST")
    for attempt in range(5):
        try:
            with urllib.request.urlopen(req, timeout=180) as r:
                payload = json.loads(r.read().decode())
            break
        except urllib.error.HTTPError as e:
            detail = e.read(1200).decode(errors="replace")
            if e.code in (429, 500, 502, 503, 504) and attempt < 4:
                delay = min(30, 3 * (2 ** attempt))
                print(f"Gemini API HTTP {e.code}; retrying in {delay}s (attempt {attempt + 2}/5).", flush=True)
                time.sleep(delay)
                continue
            raise RuntimeError(f"Gemini API HTTP {e.code}: {detail}") from None
        except urllib.error.URLError as e:
            if attempt < 4:
                delay = min(30, 3 * (2 ** attempt))
                print(f"Gemini connection failed; retrying in {delay}s (attempt {attempt + 2}/5).", flush=True)
                time.sleep(delay)
                continue
            raise RuntimeError(f"Gemini connection failed: {e.reason}") from None
    try:
        return json.loads(payload["candidates"][0]["content"]["parts"][0]["text"])
    except (KeyError, IndexError, TypeError, json.JSONDecodeError):
        raise RuntimeError("Gemini returned invalid JSON.") from None

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", default="origin/starling")
    ap.add_argument("--preview", default="origin/integration/starling-preview-unification")
    ap.add_argument("--upstream", default="upstream/v0.9.3")
    ap.add_argument("--model", default=os.getenv("GEMINI_MODEL", MODEL))
    a = ap.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    paths = [p for p in git("diff", "--name-only", f"{a.base}...{a.preview}").splitlines() if p.startswith(ALLOW)]
    if not paths:
        raise RuntimeError("No Preview changes found for the selected refs.")
    files, skipped = [], []
    for path in paths:
        base, preview = show(a.base, path), show(a.preview, path)
        if preview is None:
            skipped.append(path + ": Preview source unavailable")
            continue
        upstream_path = next((candidate for candidate in upstream_candidates(path)
                              if show(a.upstream, candidate) is not None), None)
        upstream = show(a.upstream, upstream_path) if upstream_path else None
        # Large source files are reviewed in aligned line windows rather than silently skipped.
        # Slice reviews are findings-only: Gemini must not emit partial unified diffs that could
        # be mistaken for applicable whole-file patches.
        sources = {
            "base": (base or "(absent)").splitlines(),
            "preview": preview.splitlines(),
            "upstream": (upstream if upstream is not None else "(absent in v0.9.3)").splitlines(),
        }
        total_lines = max(len(v) for v in sources.values())
        start = 0
        while start < total_lines:
            end, size = start, 0
            while end < total_lines:
                line_size = sum(len(v[end]) if end < len(v) else 0 for v in sources.values()) + 32
                if end > start and size + line_size > 15000:
                    break
                size += line_size
                end += 1
            sliced = {k: "\\n".join(v[start:end]) if start < len(v) else "(no lines in this window)"
                      for k, v in sources.items()}
            is_slice = total_lines > end or start > 0 or any(len(v) > 24000 for v in (base or "", preview, upstream or ""))
            files.append({"path":path,"upstream_path":upstream_path or "(no direct equivalent found)",
                          "line_window":[start + 1,end],"slice_review_only":is_slice,**sliced})
            start = end
    groups = {}
    for item in files:
        p = item["path"].lower()
        group = "pvp-ui" if any(x in p for x in ("pvp","orb","gizmos","hitbox")) else \
                "ui" if any(x in p for x in ("options_ui","boot.rs","lang/","debug_keys")) else \
                "downloads" if ("starling-account/src/files" in p or "starling-account/src/java" in p) else \
                "android-ci" if ("android" in p or p.startswith(".github/")) else "core"
        groups.setdefault(group, []).append(item)
    results, index = [], 0
    for group, items in sorted(groups.items()):
        batch, size = [], 0
        batches = []
        for item in items:
            n = sum(len(item[k]) for k in ("base","preview","upstream")) + len(item["path"])
            if batch and size + n > 90000:
                batches.append(batch); batch, size = [], 0
            batch.append(item); size += n
        if batch: batches.append(batch)
        for batch in batches:
            index += 1
            prompt = ("Category: " + group + ". Review batch " + str(index) + ".\n"
                "Target official version: " + a.upstream + ". Return the required JSON schema. "
                "For slice_review_only=true entries, return findings/manual_checks only and NO patches; "
                "the slices are not safe standalone patch targets. For complete entries, diffs must apply "
                "to the exact supplied upstream file and the patch path MUST equal upstream_path, not path. "
                "If upstream_path says no direct equivalent was found, return findings/manual_checks only.\n"
                + json.dumps(batch, ensure_ascii=False))
            result = request(a.model, prompt)
            if not isinstance(result, dict): raise RuntimeError("Gemini result was not an object.")
            result["batch"] = index
            result["category"] = group
            results.append(result)
            (OUT / f"batch-{index:02d}-{group}.json").write_text(json.dumps(result,ensure_ascii=False,indent=2))
    findings, patches, manual, summaries = [], [], [], []
    for r in results:
        if r.get("summary"): summaries.append(str(r["summary"]))
        for k, dest in (("findings",findings),("patches",patches),("manual_checks",manual)):
            if isinstance(r.get(k), list): dest.extend(r[k])
    valid = []
    allowed_patch_paths = {item["upstream_path"] for item in files
                           if item["upstream_path"] != "(no direct equivalent found)"}
    for p in patches:
        if (isinstance(p,dict) and p.get("path") in allowed_patch_paths
                and str(p.get("unified_diff","")).startswith("--- ")):
            valid.append(p)
        else:
            manual.append("Rejected patch without an exact mapped upstream target path.")
    report = {"model":a.model,"base":a.base,"preview":a.preview,"upstream":a.upstream,
        "files_reviewed":len(files),"batches":len(results),"summaries":summaries,
        "findings":findings,"patches":valid,"manual_checks":manual,"skipped":skipped,
        "note":"Review-only output. No source file was changed and no patch was applied."}
    (OUT/"review-report.json").write_text(json.dumps(report,ensure_ascii=False,indent=2))
    with (OUT/"proposed-patches.diff").open("w") as f:
        for p in valid: f.write("\n# "+p["path"]+" — "+str(p.get("reason",""))+"\n"+p["unified_diff"]+"\n")
    summary = os.getenv("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary,"a") as f:
            f.write("# Gemini migration review\n\nFiles reviewed: "+str(len(files))+
                    "\n\nBatches: "+str(len(results))+"\n\nFindings: "+str(len(findings))+
                    "\n\nProposed patches: "+str(len(valid))+
                    "\n\nReview-only; no repository source files were changed.\n")
    print(json.dumps({"files_reviewed":len(files),"batches":len(results),
                      "findings":len(findings),"patches":len(valid),"skipped":skipped},indent=2))
    return 0

if __name__ == "__main__":
    try: sys.exit(main())
    except Exception as e:
        print("::error::"+str(e),file=sys.stderr); sys.exit(1)
