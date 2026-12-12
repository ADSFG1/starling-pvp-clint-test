import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools" / "ci"))
import ci_agent_report as report


class CiAgentReportSafetyTests(unittest.TestCase):
    def test_redacts_github_tokens_and_authorization_headers(self):
        token = "ghp_" + "T" * 36
        value = report.redact(f"token={token}\nAuthorization: Bearer {token}")
        self.assertNotIn(token, value)
        self.assertGreaterEqual(value.count(report.REDACTED), 2)

    def test_redacts_secret_assignments_and_private_keys(self):
        key = "-----BEGIN PRIVATE KEY-----\nprivate-material\n-----END PRIVATE KEY-----"
        value = report.redact("api_key=super-secret\n" + key)
        self.assertNotIn("super-secret", value)
        self.assertNotIn("private-material", value)
        self.assertGreaterEqual(value.count(report.REDACTED), 2)

    def test_bounds_logs_after_redaction(self):
        value = report.bounded_log("x" * 40 + "\npassword=hunter2", limit=20)
        self.assertLessEqual(len(value.split("\n[log excerpt truncated]")[0]), 20)
        self.assertNotIn("hunter2", value)

    def test_report_is_deterministic_when_timestamp_is_supplied(self):
        token = "github_pat_" + "Z" * 30
        value = report.build_incident_report(
            repository="owner/repo",
            workflow="checks",
            run_id=42,
            run_url="https://github.com/owner/repo/actions/runs/42",
            branch="feature",
            commit_sha="abc123",
            generated_at="2026-12-12T00:00:00Z",
            jobs=[{
                "name": "lint",
                "conclusion": "failure",
                "failed_step": "unit tests",
                "log_excerpt": f"Authorization: Bearer {token}",
            }],
        )
        self.assertIn("Starling CI incident report", value)
        self.assertIn("Failed step: unit tests", value)
        self.assertNotIn(token, value)
        self.assertIn(report.REDACTED, value)
        self.assertEqual(value, report.build_incident_report(
            repository="owner/repo",
            workflow="checks",
            run_id=42,
            run_url="https://github.com/owner/repo/actions/runs/42",
            branch="feature",
            commit_sha="abc123",
            generated_at="2026-12-12T00:00:00Z",
            jobs=[{
                "name": "lint",
                "conclusion": "failure",
                "failed_step": "unit tests",
                "log_excerpt": f"Authorization: Bearer {token}",
            }],
        ))

    def test_metadata_newlines_are_flattened(self):
        value = report.build_incident_report(
            repository="owner/repo\n## injected",
            workflow="checks",
            run_id=1,
            run_url="https://example.invalid",
            branch="feature",
            commit_sha="abc",
            jobs=[],
            generated_at="fixed",
        )
        self.assertNotIn("owner/repo\n## injected", value)
        self.assertIn("owner/repo ## injected", value)


if __name__ == "__main__":
    unittest.main()
