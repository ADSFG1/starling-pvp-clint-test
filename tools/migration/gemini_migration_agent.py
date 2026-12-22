#!/usr/bin/env python3
"""Review-only Gemini migration agent. It proposes patches; it never edits the checkout."""
from __future__ import annotations
import argparse, hashlib, json, os, subprocess, sys, time, urllib.error, urllib.request
from pathlib import Path

OUT = Path("target/gemini-migration-review")
CACHE = Path("target/gemini-migration-cache")
CACHE_VERSION = "v2"
MODEL = "gemini-3.5-flash-lite"
FALLBACK_MODEL = "gemini-3.1-flash-lite"
API = "https://generativelanguage.googleapis.com/v1beta/models"
ALLOW = (".github/workflows/", ".github/scripts/", ".maestro/", "crates/", "packaging/android/", "tools/", "docs/", "Cargo.toml", "Cargo.lock")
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

For crates/starling-account/src/files.rs, preserve UPSTREAM's version_file_pinned,
download_reusing, take_asset, reused_assets, request/agent configuration and 16-worker
connection pool unless a narrowly scoped change is demonstrably required. Never rename
Sunrise paths or documentation to Horizon. Do not delete unrelated upstream functions.
"""

def git(*args):
    p = subprocess.run(["git", *args], text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if p.returncode:
        raise RuntimeError(p.stderr.strip() or "git command failed")
    return p.stdout

def show(ref, path):
    p = subprocess.run(["git", "show", f"{ref}:{path}"], text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return p.stdout if p.returncode == 0 else None

def diff_refs(left_ref, left_path, right_ref, right_path, context=14):
    p = subprocess.run(
        ["git", "diff", f"--unified={context}", f"{left_ref}:{left_path}", f"{right_ref}:{right_path}"],
        text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE
    )
    return p.stdout if p.returncode in (0, 1) else ""

def upstream_candidates(path):
    candidates = [path]
    replacements = (
        ("crates/horizon-client-render/src/options_ui/draw.rs", "crates/sunrise-client-render/src/options_ui/draw.rs"),
        ("crates/horizon-client-render/src/options_ui/layout.rs", "crates/sunrise-client-render/src/options_ui/layout.rs"),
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

def configured_api_keys():
    # Read secrets only from the process environment; never print or persist them.
    names = ("GEMINI_API_KEY", "GEMINI_API_KEY2", "GEMINI_API_KEY3")
    keys = [os.environ.get(name, "").strip() for name in names]
    keys = list(dict.fromkeys(key for key in keys if key))
    if not keys:
        raise RuntimeError("No Gemini API key is configured.")
    return keys

def request_one(model, prompt, key):
    body = {"contents":[{"role":"user","parts":[{"text":SYSTEM + "\n\n" + prompt}]}],
            "generationConfig":{"responseMimeType":"application/json","maxOutputTokens":24576}}
    req = urllib.request.Request(f"{API}/{model}:generateContent", data=json.dumps(body).encode(),
        headers={"Content-Type":"application/json","x-goog-api-key":key}, method="POST")
    for attempt in range(3):
        try:
            with urllib.request.urlopen(req, timeout=180) as r:
                payload = json.loads(r.read().decode())
            try:
                return json.loads(payload["candidates"][0]["content"]["parts"][0]["text"]), payload.get("usageMetadata", {})
            except (KeyError, IndexError, TypeError, json.JSONDecodeError):
                raise RuntimeError(f"{model} returned invalid JSON.") from None
        except urllib.error.HTTPError as e:
            detail = e.read(1200).decode(errors="replace")
            if e.code in (400, 401, 403, 429):
                # A quota-limited or rejected key should not block the remaining keys.
                raise RuntimeError(f"{model}: key rejected or quota limited (HTTP {e.code}): {detail}") from None
            if e.code in (500, 502, 503, 504) and attempt < 2:
                delay = (5, 15, 30)[attempt]
                print(f"{model}: transient HTTP {e.code}; retrying in {delay}s ({attempt + 2}/3).", flush=True)
                time.sleep(delay)
                continue
            raise RuntimeError(f"{model}: HTTP {e.code}: {detail}") from None
        except urllib.error.URLError as e:
            if attempt < 2:
                delay = (5, 15, 30)[attempt]
                print(f"{model}: connection failed; retrying in {delay}s ({attempt + 2}/3).", flush=True)
                time.sleep(delay)
                continue
            raise RuntimeError(f"{model}: connection failed: {e.reason}") from None

def request(prompt, primary, fallback):
    errors = []
    keys = configured_api_keys()
    for model in dict.fromkeys((primary, fallback)):
        for key_index, key in enumerate(keys, start=1):
            try:
                result, usage = request_one(model, prompt, key)
                return result, model, usage
            except Exception as e:
                errors.append(str(e))
                print(
                    f"Gemini model {model}, configured key slot {key_index}/{len(keys)} unavailable: {e}",
                    flush=True
                )
    raise RuntimeError("All configured Gemini model/key combinations failed: " + " | ".join(errors))

def request_cached(prompt, primary, fallback):
    """Reuse an identical successful review across workflow reruns without another API call."""
    CACHE.mkdir(parents=True, exist_ok=True)
    models = list(dict.fromkeys((primary, fallback)))
    digest = hashlib.sha256(
        (CACHE_VERSION + "\\0" + SYSTEM + "\\0" + "\\0".join(models) + "\\0" + prompt).encode("utf-8")
    ).hexdigest()
    entry = CACHE / (digest + ".json")
    if entry.is_file():
        try:
            cached = json.loads(entry.read_text(encoding="utf-8"))
            if cached.get("cache_version") == CACHE_VERSION and isinstance(cached.get("result"), dict):
                print("Gemini cache hit; skipped API request.", flush=True)
                return cached["result"], cached.get("model", models[0]), cached.get("usage", {}), True
        except (OSError, json.JSONDecodeError):
            pass
    result, model, usage = request(prompt, primary, fallback)
    temporary = entry.with_suffix(".tmp")
    temporary.write_text(json.dumps({
        "cache_version": CACHE_VERSION, "result": result, "model": model, "usage": usage
    }, ensure_ascii=False), encoding="utf-8")
    temporary.replace(entry)
    return result, model, usage, False

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", default="origin/starling")
    ap.add_argument("--preview", default="origin/integration/starling-preview-unification")
    ap.add_argument("--upstream", default="upstream/v0.9.3")
    ap.add_argument("--model", default=os.getenv("GEMINI_MODEL", MODEL))
    ap.add_argument("--fallback-model", default=os.getenv("GEMINI_FALLBACK_MODEL", FALLBACK_MODEL))
    a = ap.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("batch-*.json"):
        old.unlink()
    for old in (OUT / "review-report.json", OUT / "proposed-patches.diff"):
        if old.exists(): old.unlink()

    paths = [p for p in git("diff", "--name-only", f"{a.base}...{a.preview}").splitlines() if p.startswith(ALLOW)]
    if not paths:
        raise RuntimeError("No Preview changes found for the selected refs.")

    files, skipped, manual_port = [], [], []
    for path in paths:
        if path == "Cargo.lock":
            skipped.append("Cargo.lock: regenerate from the selected workspace with Cargo; do not merge lockfile slices.")
            continue
        base, preview = show(a.base, path), show(a.preview, path)
        if preview is None:
            skipped.append(path + ": Preview source unavailable")
            continue
        upstream_path = next((candidate for candidate in upstream_candidates(path)
                              if show(a.upstream, candidate) is not None), None)
        upstream = show(a.upstream, upstream_path) if upstream_path else None
        if upstream_path is None:
            manual_port.append({
                "preview_path": path,
                "reason": "No direct upstream file mapping was found; identify the Sunrise integration point manually before porting."
            })
            continue

        large = any(len(s or "") > 24000 for s in (base, preview, upstream))
        if large:
            # The only Preview delta is BASE -> PREVIEW. Comparing UPSTREAM -> PREVIEW
            # also includes unrelated upstream changes and can multiply prompt size.
            base_delta = diff_refs(a.base, path, a.preview, path, 8) if base is not None else preview
            if not base_delta:
                skipped.append(path + ": no Preview-specific delta against the baseline.")
                continue
            if len(base_delta) > 50000 or len(upstream) > 50000:
                manual_port.append({
                    "preview_path": path, "upstream_path": upstream_path,
                    "reason": "Large-file review exceeded the safe compact-context limit; split by function or review manually rather than sending a truncated file."
                })
                continue
            files.append({
                "path": path, "upstream_path": upstream_path,
                "diff_context_only": True, "slice_review_only": False,
                "base_preview_diff": base_delta,
                "upstream_source": upstream
            })
        else:
            # Send only the intentional Preview delta plus the official target.
            # This avoids repeating complete BASE and PREVIEW copies in each prompt.
            preview_changes = diff_refs(a.base, path, a.preview, path, 12) if base is not None else ""
            if not preview_changes:
                preview_changes = preview
            files.append({
                "path": path, "upstream_path": upstream_path,
                "diff_context_only": False, "slice_review_only": False,
                "preview_changes": preview_changes,
                "upstream_source": upstream
            })

    groups = {}
    for item in files:
        p = item["path"].lower()
        group = "pvp-ui" if any(x in p for x in ("pvp","orb","gizmos","hitbox")) else \
                "ui" if any(x in p for x in ("options_ui","boot.rs","lang/","debug_keys")) else \
                "downloads" if ("starling-account/src/files" in p or "starling-account/src/java" in p) else \
                "android-ci" if ("android" in p or p.startswith(".github/") or p.startswith(".maestro/")) else "core"
        groups.setdefault(group, []).append(item)

    results, failures, index, used_models = [], [], 0, []
    token_usage = {"promptTokenCount": 0, "candidatesTokenCount": 0, "totalTokenCount": 0}
    def save_report():
        findings, patches, manual, summaries = [], [], [], []
        for result in results:
            if result.get("summary"): summaries.append(str(result["summary"]))
            for key, dest in (("findings", findings), ("patches", patches), ("manual_checks", manual)):
                if isinstance(result.get(key), list): dest.extend(result[key])
        valid = []
        allowed_patch_paths = {item["upstream_path"] for item in files}
        for patch in patches:
            diff_text = str(patch.get("unified_diff", "")) if isinstance(patch, dict) else ""
            if (isinstance(patch, dict) and patch.get("path") in allowed_patch_paths
                    and (diff_text.startswith("--- ") or diff_text.startswith("diff --git "))):
                valid.append(patch)
            else:
                manual.append("Rejected patch without an exact mapped upstream target path.")
        report = {
            "models_used": list(dict.fromkeys(used_models)), "token_usage": token_usage,
            "base": a.base, "preview": a.preview,
            "upstream": a.upstream, "files_reviewed": len(files), "batches_completed": len(results),
            "batch_failures": failures, "summaries": summaries, "findings": findings,
            "patches": valid, "manual_checks": manual, "manual_port_required": manual_port,
            "skipped": skipped,
            "note": "Review-only output. No source file was changed and no patch was applied."
        }
        (OUT / "review-report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2))
        with (OUT / "proposed-patches.diff").open("w") as output:
            for patch in valid:
                output.write("\n# " + patch["path"] + " — " + str(patch.get("reason", "")) + "\n")
                output.write(patch["unified_diff"] + "\n")
        return report

    for group, items in sorted(groups.items()):
        batch, size, batches = [], 0, []
        for item in items:
            n = len(json.dumps(item, ensure_ascii=False))
            if batch and size + n > 65000:
                batches.append(batch); batch, size = [], 0
            batch.append(item); size += n
        if batch: batches.append(batch)
        for batch in batches:
            index += 1
            prompt = (
                "Category: " + group + ". Review batch " + str(index) + ". Target official version: " + a.upstream + ". "
                "Return the required JSON schema. For normal entries, preview_changes is the exact BASE-to-PREVIEW "
                "change and upstream_source is the complete official target file; port only the intentional change "
                "onto upstream_source. For diff_context_only=true entries, base_preview_diff contains ONLY the "
                "intentional Preview delta and upstream_source is the complete official target file. Port only that "
                "delta onto the official source; do not copy unrelated changes. Propose a patch only when context "
                "is sufficient. The patch path MUST equal upstream_path, not path. "
                "If context is insufficient, return findings/manual_checks only. Never invent missing context or "
                "return patches for paths not supplied as upstream_path.\n" +
                json.dumps(batch, ensure_ascii=False)
            )
            try:
                result, model_used, usage, cache_hit = request_cached(prompt, a.model, a.fallback_model)
                if not cache_hit:
                    for key in token_usage:
                        token_usage[key] += int(usage.get(key, 0) or 0)
                if not isinstance(result, dict):
                    raise RuntimeError("Gemini result was not an object.")
                used_models.append(model_used)
                result["batch"] = index
                result["category"] = group
                results.append(result)
                (OUT / f"batch-{index:02d}-{group}.json").write_text(json.dumps(result, ensure_ascii=False, indent=2))
                save_report()
            except Exception as e:
                failures.append({"batch": index, "category": group, "error": str(e)})
                save_report()
                print(f"Batch {index} failed; saved partial report: {e}", file=sys.stderr, flush=True)
                if len(failures) >= 2:
                    print("Stopping further Gemini calls after two failed batches; partial report is preserved.", flush=True)
                    break
        if len(failures) >= 2:
            break

    report = save_report()
    summary = os.getenv("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a") as output:
            output.write("# Gemini migration review\n\nFiles reviewed: " + str(len(files)) +
                "\n\nBatches completed: " + str(len(results)) +
                "\n\nFindings: " + str(len(report["findings"])) +
                "\n\nProposed patches: " + str(len(report["patches"])) +
                "\n\nManual port tasks: " + str(len(manual_port)) +
                "\n\nBatch failures: " + str(len(failures)) +
                "\n\nReview-only; no repository source files were changed.\n")
    print(json.dumps({
        "files_reviewed": len(files), "batches_completed": len(results),
        "findings": len(report["findings"]), "patches": len(report["patches"]),
        "manual_port_required": len(manual_port), "batch_failures": len(failures)
    }, indent=2))
    return 1 if failures else 0

if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as e:
        print("::error::" + str(e), file=sys.stderr)
        sys.exit(1)
