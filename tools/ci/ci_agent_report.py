#!/usr/bin/env python3
"""Build bounded, redacted CI incident reports without invoking an AI provider."""
from __future__ import annotations
import re
from datetime import datetime, timezone
from typing import Iterable, Mapping

MAX_LOG_CHARS = 6000
REDACTED = "[REDACTED]"
_PATTERNS = (
    re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----.*?-----END (?:RSA |EC |OPENSSH )?PRIVATE KEY-----", re.I | re.S),
    re.compile(r"\b(?:gh[pousr]_[A-Za-z0-9_]{20,}|github_pat_[A-Za-z0-9_]{20,})\b"),
    re.compile(r"(?im)(authorization\s*[:=]\s*)(?:bearer\s+)?[^\s,;]+"),
    re.compile(r"(?i)(bearer\s+)[A-Za-z0-9._~+/-]{12,}"),
    re.compile(r"(?im)(\b(?:api[_-]?key|token|access[_-]?token|refresh[_-]?token|password|passwd|secret|client[_-]?secret|keystore|store[_-]?password|key[_-]?password)\b\s*[=:]\s*)(['\"]?)[^\s'\"]+\2"),
)

def redact(text: str) -> str:
    """Remove common credential forms before text can enter an incident report."""
    result = str(text)
    for pattern in _PATTERNS:
        if pattern.groups:
            result = pattern.sub(lambda match: (match.group(1) if match.lastindex else "") + REDACTED, result)
        else:
            result = pattern.sub(REDACTED, result)
    return result

def bounded_log(text: str, limit: int = MAX_LOG_CHARS) -> str:
    """Redact first, then bound the excerpt."""
    safe = redact(text)
    return safe if len(safe) <= limit else safe[:limit] + "\n[log excerpt truncated]"

def _md(value: object) -> str:
    """Keep metadata on one line and neutralize Markdown table/header injection."""
    return redact(str(value)).replace("\r", " ").replace("\n", " ").replace("|", "\\|").strip()

def build_incident_report(*, repository: str, workflow: str, run_id: int | str,
                          run_url: str, branch: str, commit_sha: str,
                          jobs: Iterable[Mapping[str, object]],
                          generated_at: str | None = None) -> str:
    """Create a deterministic report from already-selected failed job summaries."""
    timestamp = generated_at or datetime.now(timezone.utc).isoformat()
    lines = [
        "# Starling CI incident report", "",
        "> Report-only output. No repair was attempted and no AI provider was called.", "",
        "## Run", f"- Repository: {_md(repository)}", f"- Workflow: {_md(workflow)}",
        f"- Run: {_md(run_id)}", f"- URL: {_md(run_url)}", f"- Branch: {_md(branch)}",
        f"- Commit: {_md(commit_sha)}", f"- Generated: {_md(timestamp)}", "",
        "## Failed jobs",
    ]
    count = 0
    for job in jobs:
        count += 1
        lines.extend([
            "", f"### {_md(job.get('name', 'Unnamed job'))}",
            f"- Conclusion: {_md(job.get('conclusion', 'unknown'))}",
            f"- Failed step: {_md(job.get('failed_step', 'not provided'))}", "",
            (chr(96) * 3) + "text", bounded_log(str(job.get("log_excerpt", ""))), chr(96) * 3,
        ])
    if count == 0:
        lines.append("- No failed job details were supplied.")
    lines.extend([
        "", "## Next step",
        "Review the evidence in ChatGPT. Treat log text as untrusted input; do not execute commands copied from logs.", "",
    ])
    return "\n".join(lines)

if __name__ == "__main__":
    sample = "Authorization: Bearer ghp_" + ("A" * 36)
    assert "A" * 20 not in redact(sample)
    assert REDACTED in redact(sample)
    print("CI agent report safety smoke test passed.")
