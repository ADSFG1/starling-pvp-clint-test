#!/usr/bin/env python3
"""Independent read-only Gemini review of a pull request's Rust diff."""
import json, os, subprocess, sys, time, urllib.error, urllib.request
from pathlib import Path
OUT = Path('target/independent-review')
MODEL = os.getenv('INDEPENDENT_REVIEW_MODEL', 'gemini-3.1-flash-lite')
API = 'https://generativelanguage.googleapis.com/v1beta/models'
SYSTEM = '''You are an independent senior Rust reviewer. Review only the supplied PR diff. Do not edit files or generate patches. Report only actionable defects: compile errors, logic errors, incorrect reach/occlusion, persistence bugs, regressions, security issues, or missing tests hiding a concrete defect. For gameplay-affecting changes, scrutinize whether automated tests cover both positive and negative cases, persistence/restart behaviour, touch input, and real in-world behaviour. Explicitly identify any runtime/gameplay validation that is absent or cannot be established from the diff. You have no Android device, emulator, game assets, or ability to launch or play the game; therefore you MUST NOT claim or imply hands-on gameplay testing, visual verification, APK installation, or device testing. Do not treat a successful build, unit test, or static review as gameplay validation. If runtime evidence is not included in the supplied diff, say it remains unverified and list the exact missing checks. Ignore style and speculation. Return JSON only with keys summary and findings. Each finding must include severity, file, changed line or nearest function, title, why it is a defect or validation gap, and a concrete correction. If no confirmed code issues, findings may be empty, but the summary must still state any unverified runtime requirements. Do not claim tests passed. Do not recommend removed features.'''
def git(*args):
    p = subprocess.run(['git', *args], text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if p.returncode: raise RuntimeError(p.stderr.strip() or 'git command failed')
    return p.stdout
def api_keys():
    names = ('GEMINI_API_KEY', 'GEMINI_API_KEY2', 'GEMINI_API_KEY3')
    result = list(dict.fromkeys(os.getenv(n, '').strip() for n in names if os.getenv(n, '').strip()))
    if not result: raise RuntimeError('No Gemini API key is configured for independent review.')
    return result
def review(prompt):
    errors = []
    for index, key in enumerate(api_keys(), 1):
        body = {'contents':[{'role':'user','parts':[{'text':SYSTEM + '\n\n' + prompt}]}], 'generationConfig':{'responseMimeType':'application/json','maxOutputTokens':5000}}
        req = urllib.request.Request(API + '/' + MODEL + ':generateContent', data=json.dumps(body).encode(), headers={'Content-Type':'application/json','x-goog-api-key':key}, method='POST')
        for attempt in range(2):
            try:
                with urllib.request.urlopen(req, timeout=120) as response: payload = json.loads(response.read().decode())
                result = json.loads(payload['candidates'][0]['content']['parts'][0]['text'])
                return result, payload.get('usageMetadata', {})
            except urllib.error.HTTPError as error:
                detail = error.read(1000).decode(errors='replace')
                if error.code in (400,401,403,429): errors.append('key slot ' + str(index) + ': HTTP ' + str(error.code)); break
                if error.code in (500,502,503,504) and attempt == 0: time.sleep(5); continue
                errors.append('key slot ' + str(index) + ': HTTP ' + str(error.code) + ': ' + detail); break
            except (urllib.error.URLError, KeyError, IndexError, TypeError, json.JSONDecodeError) as error:
                errors.append('key slot ' + str(index) + ': ' + str(error)); break
    raise RuntimeError('Independent reviewer failed: ' + ' | '.join(errors))
def main():
    base, head = os.environ['BASE_SHA'], os.environ['HEAD_SHA']
    OUT.mkdir(parents=True, exist_ok=True); target = OUT / 'report.json'
    if target.is_file():
        try:
            cached = json.loads(target.read_text())
            if cached.get('head_sha') == head: print('Independent review cache hit.'); return 0
        except (OSError, json.JSONDecodeError): pass
    diff = git('diff','--no-ext-diff','--unified=10',base,head,'--','*.rs')
    if not diff.strip(): report = {'summary':'No Rust source changes in this PR.','findings':[],'usage':{}}
    elif len(diff) > 42000: report = {'summary':'Diff exceeds safe review context; manual review required.','findings':[],'manual_review_required':True,'usage':{}}
    else:
        result, usage = review('Review this exact Rust diff. PR head: ' + head + '\n\n' + diff)
        if not isinstance(result,dict) or not isinstance(result.get('findings'),list): raise RuntimeError('Invalid reviewer report schema.')
        report = {'summary':str(result.get('summary','')),'findings':result['findings'],'usage':usage,'read_only':True}
    report.update({'head_sha':head,'model':MODEL})
    target.write_text(json.dumps(report,ensure_ascii=False,indent=2))
    print(json.dumps({'model':MODEL,'findings':len(report.get('findings',[])),'manual_review_required':report.get('manual_review_required',False),'usage':report.get('usage',{})}))
    summary = os.getenv('GITHUB_STEP_SUMMARY')
    if summary:
        with open(summary,'a',encoding='utf-8') as out:
            out.write('# Independent Rust review\n\n' + report['summary'] + '\n\n')
            for f in report.get('findings',[]): out.write('- ' + str(f.get('severity','?')) + ' ' + str(f.get('file','?')) + ': ' + str(f.get('title','Finding')) + ' — ' + str(f.get('why','')) + '\n')
    return 0
if __name__ == '__main__':
    try: sys.exit(main())
    except Exception as error: print('::error::' + str(error),file=sys.stderr); sys.exit(1)