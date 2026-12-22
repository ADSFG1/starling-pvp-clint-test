#!/usr/bin/env bash
set -Eeuo pipefail

mkdir -p target/maestro-results

bash .github/scripts/android-emulator-smoke.sh

maestro_status=0
maestro test \
  --format=JUNIT \
  --output=target/maestro-results/maestro-report.xml \
  --test-output-dir=target/maestro-results \
  .maestro/android-smoke.yml || maestro_status=$?

# Keep compound shell syntax in this script, not in the emulator action's
# line-oriented script input.
if [[ -f target/maestro-results/maestro-report.xml ]]; then
  if python3 -c 'import sys,xml.etree.ElementTree as ET; r=ET.parse("target/maestro-results/maestro-report.xml").getroot(); suites=[r] if r.tag=="testsuite" else list(r.iter("testsuite")); tests=sum(int(s.attrib.get("tests","0")) for s in suites); failures=sum(int(s.attrib.get("failures","0")) for s in suites); errors=sum(int(s.attrib.get("errors","0")) for s in suites); sys.exit(0 if tests>0 and failures==0 and errors==0 else 1)'; then
    if [[ "$maestro_status" -ne 0 ]]; then
      echo "::warning::Maestro returned $maestro_status, but its JUnit report confirms every flow passed."
    fi
    maestro_status=0
  else
    maestro_status=1
  fi
else
  echo "::error::Maestro did not produce a JUnit report."
  maestro_status=1
fi

gemini_status=0
python3 tools/android/gemini_ui_tester.py || gemini_status=$?
if [[ "$gemini_status" -ne 0 ]]; then
  echo "::warning::Gemini UI exploration failed; inspect the uploaded report and screenshots."
fi

exit "$maestro_status"
