# Starling CI agent: MCP architecture

## Scope

This automation is separate from the Android application. It must not add MCP dependencies to the APK or change game/runtime performance.

## Operating model: GPT in ChatGPT is the human-facing lead reviewer

GPT used inside the ChatGPT app is the primary review and decision-making assistant for the project. It is not an API worker and must not be described as running continuously in the background.

The independent GitHub Actions agent observes CI failures and uses configured model APIs as assistant analysts. It produces a structured, redacted incident report that GPT can inspect through the GitHub connection/MCP when the user opens ChatGPT and requests review.

Important platform boundary: a GitHub Actions worker cannot silently inject a message into, wake, or continue an existing ChatGPT app conversation. It can publish a report to GitHub and send a notification that a report is ready. GPT reviews that report when the user invokes it in ChatGPT.

## Roles and decision flow

1. GitHub Actions detects a completed failed CI run.
2. The worker gathers only the relevant failed job/step context and redacts it.
3. Configured assistant model APIs (for example Gemini, Groq-hosted models, DeepSeek, Claude, or Grok where an eligible API plan/credit exists) independently diagnose the failure or propose a bounded patch. Provider support is adapter-based and optional.
4. The coordinator classifies the result:
   - **High confidence + checks pass:** it may create/update a dedicated repair branch and open a draft PR with evidence. It sends a success notification.
   - **Uncertain, conflicting, or checks fail:** it does not claim a fix. It publishes a structured review report containing the suspected files/locations, evidence, competing hypotheses, proposed changes, and failed validation details, then notifies the user that GPT review is needed.
5. The user opens ChatGPT and asks GPT to review the report through the connected GitHub tools/MCP. GPT evaluates the evidence and recommends the next step. Any additional write action remains subject to the configured approval boundary.

## MCP components

1. **GitHub MCP server (official):** the GitHub-facing tool provider for repository metadata, Actions runs/logs, branches, commits and pull requests. It is an external service/process, not a dependency to bundle into Starling.
2. **Starling CI MCP service (project-specific):** a narrow adapter for this repository's CI workflow. It exposes only the operations the repair agent needs: inspect completed checks, retrieve bounded/redacted failure context, read incident reports, create/update a dedicated repair branch, push a proposed patch, and open a draft PR. It must not expose signing secrets, release environments, arbitrary secret reads, or release publishing.
3. **ChatGPT connection:** GPT in the ChatGPT app uses the authenticated GitHub/MCP connection to read the published incident report when the user requests a review. This is a user-invoked review path, not a background API call to a ChatGPT session.

The repository already has `crates/horizon-mcp`, used by the launcher/game control servers. That protocol crate is not the GitHub CI agent and must not be repurposed to give a remote agent access to a player's launcher or game.

## Model-provider architecture

The repair agent must use a provider-neutral adapter so providers can be enabled or disabled through server-side configuration without changing the Android app or CI workflow logic.

Potential assistant providers include:
- **Google Gemini API**
- **Groq-hosted models**
- **DeepSeek API**
- **Anthropic Claude API**
- **xAI Grok API**
- **OpenAI API**, only if the user separately chooses to configure it; it is not required for GPT-in-ChatGPT review.

Free-tier policy:
- Prefer providers and models with an explicitly available free quota for the user's account and region. Free quotas, model availability, and rate limits can change; verify them at setup time.
- Never assume that a consumer chatbot subscription includes API credits.
- Never silently fall back to a paid model or paid endpoint. If no free quota is available, skip that provider and continue with eligible configured providers.
- Do not promise that all providers can run simultaneously for free or that free quotas are unlimited.
- Provider credentials are optional and configured independently. Missing credentials or exhausted free quotas must not break ordinary CI.

Requirements:
- Each provider is configured independently with its own API credential stored only in GitHub Actions secrets or a dedicated secret manager. Never commit credentials or print them in logs.
- Use an explicit provider enablement and priority policy. Parallel analysis is allowed only for providers explicitly enabled and eligible under the free-only policy; do not silently send source code or logs to every provider.
- Send each provider only the minimum redacted failure context required. Make provider selection, model identifiers, rate-limit outcomes, and usage limits auditable without recording secrets or full sensitive prompts.
- Enforce zero-paid-spend behavior: no paid fallback, no automatic billing activation, and no requests to providers unless their configured policy permits the request.
- Use bounded retries and a per-incident request budget. Avoid retry loops and duplicate repair branches/PRs for the same failed run.
- Treat model output as an untrusted proposed patch. Validate paths against an allowlist, reject changes to workflows, release configuration, signing code, credentials, and unrelated files, then run required checks before opening a draft PR.
- Do not give any model provider direct access to GitHub credentials, repository secrets, signing keys, or release permissions. GitHub operations remain behind the narrow CI service.

## Incident report contract

Every report intended for GPT review should be a versioned Markdown or JSON artifact containing:
- repository, branch, commit SHA, workflow/run URL, and timestamp;
- failed job and step names, with bounded and redacted log excerpts;
- exact suspected file paths and line/function references when available;
- concise root-cause hypothesis with supporting evidence and confidence;
- each provider's independent diagnosis and proposed patch summary, clearly attributed;
- disagreements, unknowns, and alternative explanations;
- checks already run, exact outcomes, and any remaining validation;
- a recommended next action and whether a draft repair PR exists.

Reports must not contain API keys, GitHub tokens, signing material, private MCP URLs, personal data, or unredacted environment dumps.

## Execution flow

1. Existing `.github/workflows/ci.yml` and `.github/workflows/android.yml` remain the source of truth for checks and APK builds.
2. A separate automation trigger observes completed runs; it does not replace or weaken those workflows.
3. The agent receives only the failed job/step context needed to diagnose the failure. Logs and patches are screened for credentials, tokens, signing material, personal paths, and unrelated player data before leaving GitHub Actions.
4. Eligible providers are selected according to explicit configuration and the free-only policy.
5. The agent works only on a dedicated branch. It must rerun relevant checks and open a draft PR only when the repair passes the required validation.
6. Uncertain results are published as review reports for GPT in ChatGPT; a notification tells the user that GPT review is needed. Do not claim that GPT has already reviewed them.
7. No automatic merge, APK signing, release-key access, tag creation, or publishing is permitted.
8. A success notification is sent only after the repair branch passes its required checks. Notification delivery is configured separately and must not expose private logs or credentials.

## Security and permissions

- Keep the GitHub MCP endpoint private and authenticated. Do not put endpoint URLs, access tokens, or API keys in source files, workflow logs, artifacts, or public documentation.
- Use a narrowly scoped GitHub App/token for repository contents, Actions read access, and branch/PR writes only where required.
- Keep model-provider credentials in GitHub Actions secrets or a dedicated secret manager. Never pass signing secrets to the model or MCP service.
- Use explicit allowlists for writable paths and commands; reject workflow changes, release configuration, signing code, and secret-related files from autonomous patches.
- Limit log size, redact before model submission, and retain private diagnostics for the shortest practical period.
- Require human review before merging a repair PR or producing/publishing a signed APK.
- The notification channel and its destination must be configured explicitly; never invent a destination or send private diagnostics through an unapproved channel.

## Activation requirements

This document is architecture groundwork only. The automation is **not active** until a repair-agent runtime is implemented and deployed, its authenticated endpoint/permissions are configured, eligible provider credentials are added as secrets, a notification destination is configured, and an end-to-end test proves both the repair and uncertain-report paths. Do not claim autonomous repairs or notifications before that test.

## Current repository constraints

- `.github/workflows/ci.yml` already runs lint/tooling and verification jobs in parallel and has Rust/build caching and change-based selection. Optimize only after measuring actual run timings; do not remove correctness checks to make PRs appear faster.
- `.github/workflows/android.yml` builds four ABIs. Release signing/publishing is guarded for the upstream `starling-client/starling` repository and release tags; preserve those guards.
- Builds in this fork are Preview builds with a different application identity. Do not describe them as in-place updates of the upstream release.
