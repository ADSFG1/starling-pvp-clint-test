# Starling CI agent: MCP architecture

## Scope

This automation is separate from the Android application. It must not add MCP dependencies to the APK or change game/runtime performance.

## MCP components

1. **GitHub MCP server (official):** the GitHub-facing tool provider for repository metadata, Actions runs/logs, branches, commits and pull requests. It is an external service/process, not a dependency to bundle into Starling.
2. **Starling CI MCP service (project-specific):** a narrow adapter for this repository's CI workflow. It exposes only the operations the repair agent needs: inspect completed checks, retrieve bounded/redacted failure context, create/update a dedicated repair branch, push a proposed patch, and open a draft PR. It must not expose signing secrets, release environments, arbitrary secret reads, or release publishing.

The repository already has `crates/horizon-mcp`, used by the launcher/game control servers. That protocol crate is not the GitHub CI agent and must not be repurposed to give a remote agent access to a player's launcher or game.

## Model-provider architecture

The repair agent must use a provider-neutral adapter so providers can be enabled or disabled through server-side configuration without changing the Android app or CI workflow logic.

Initial supported providers:
- **OpenAI API** — primary provider by default.
- **Anthropic Claude API** — optional provider.
- **Google Gemini API** — optional provider.

Requirements:
- Each provider is configured independently with its own API credential stored only in GitHub Actions secrets or a dedicated secret manager. Never commit credentials or print them in logs.
- If only one provider is configured, use that provider. If multiple are configured, use an explicit priority/fallback policy; do not silently send source code or logs to every provider.
- Send each provider only the minimum redacted failure context required. Make provider selection, fallback attempts, model identifiers, token/cost limits, and outcome auditable without recording secrets or full sensitive prompts.
- Use bounded retries and a per-incident budget. Avoid retry loops and duplicate repair branches/PRs for the same failed run.
- Treat model output as an untrusted proposed patch. Validate paths against an allowlist, reject changes to workflows, release configuration, signing code, credentials, and unrelated files, then run required checks before opening a draft PR.
- Do not give any model provider direct access to GitHub credentials, repository secrets, signing keys, or release permissions. GitHub operations remain behind the narrow CI service.
- Provider support is optional: missing or unavailable provider credentials must not break ordinary CI. Report a clear non-sensitive status instead.

## Execution flow

1. Existing `.github/workflows/ci.yml` and `.github/workflows/android.yml` remain the source of truth for checks and APK builds.
2. A separate automation trigger observes completed runs; it does not replace or modify those workflows.
3. The agent receives only the failed job/step context needed to diagnose the failure. Logs and patches are screened for credentials, tokens, signing material, personal paths, and unrelated player data before leaving GitHub Actions.
4. The provider adapter selects the configured model provider according to the explicit priority/fallback policy.
5. The agent works only on a dedicated branch. It must rerun the relevant checks and open a draft PR with a concise diagnosis and test evidence.
6. No automatic merge, APK signing, release-key access, tag creation, or publishing is permitted.
7. A success notification is sent only after the repair branch passes its required checks. Notification delivery is configured separately and must not expose private logs or credentials.

## Security and permissions

- Keep the GitHub MCP endpoint private and authenticated. Do not put endpoint URLs, access tokens, or API keys in source files, workflow logs, artifacts, or public documentation.
- Use a narrowly scoped GitHub App/token for repository contents, Actions read access, and branch/PR writes only where required.
- Keep model-provider credentials in GitHub Actions secrets or a dedicated secret manager. Never pass signing secrets to the model or MCP service.
- Use explicit allowlists for writable paths and commands; reject workflow changes, release configuration, signing code, and secret-related files from autonomous patches.
- Limit log size, redact before model submission, and retain private diagnostics for the shortest practical period.
- Require human review before merging a repair PR or producing/publishing a signed APK.

## Activation requirements

This document is architecture groundwork only. The automation is **not active** until a repair-agent runtime is deployed, its authenticated endpoint is configured, required model credentials are added as secrets, and a private notification destination is configured. Do not claim autonomous repairs or notifications before an end-to-end test proves them.

## Current repository constraints

- `.github/workflows/ci.yml` already runs lint/tooling and verification jobs in parallel and has Rust/build caching and change-based selection. Optimize only after measuring actual run timings; do not remove correctness checks to make PRs appear faster.
- `.github/workflows/android.yml` builds four ABIs. Release signing/publishing is guarded for the upstream `starling-client/starling` repository and release tags; preserve those guards.
- Builds in this fork are Preview builds with a different application identity. Do not describe them as in-place updates of the upstream release.
