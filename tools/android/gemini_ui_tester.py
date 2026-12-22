#!/usr/bin/env python3
"""Bounded Gemini-driven UI exploration for Starling Preview Android emulator."""
from __future__ import annotations
import base64, hashlib, json, os, re, subprocess, sys, time, urllib.error, urllib.request
from pathlib import Path

PACKAGE = "io.github.juanluci.starling.preview"
MODEL = os.environ.get("GEMINI_MODEL", "gemini-3.5-flash-lite")
API_URL = f"https://generativelanguage.googleapis.com/v1beta/models/{MODEL}:generateContent"
OUT = Path("target/maestro-results/gemini")
MAX_STEPS = 12
TIME_BUDGET = 240
MAX_IMAGE_BYTES = 8 * 1024 * 1024

SYSTEM = """You are a cautious Android UI QA tester for Starling Preview.
Explore only safe, reversible launcher UI navigation and settings.
Never launch a game/world, download/install anything, open a browser/external app,
sign in, submit personal data, change account/security settings, purchase, delete,
clear data/cache, grant permissions, or confirm destructive/system dialogs.
Do not enter text or secrets. If a screen asks for permission, sign-in, external app,
download, purchase, deletion, or confirmation, choose finish immediately.
Use only the visible screen as evidence. Do not claim a feature works unless observed.
Prefer opening menus and returning with Back. Avoid repeating the same tap.
Stop if the app becomes unresponsive or leaves the app.
If a tap or swipe does not change the screen, do not repeat it. If the same tap target is suggested twice, finish with a short explanation.
Return exactly one JSON object, no markdown:
{"action":"tap|swipe|back|wait|finish","x":0.0,"y":0.0,
 "end_x":0.0,"end_y":0.0,"duration_ms":350,"reason":"short explanation",
 "summary":"only for finish"}
Coordinates are normalized 0..1 relative to screenshot.
tap needs x,y. swipe needs x,y,end_x,end_y,duration_ms.
back, wait, finish need no coordinates."""

def cmd(args, timeout=20, check=True):
    p = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
    if check and p.returncode:
        raise RuntimeError(f"Command failed ({p.returncode}): {p.stderr.decode(errors='replace')[-800:]}")
    return p.stdout

def adb(*args, timeout=20):
    return cmd(["adb", *args], timeout=timeout)

def screen_size():
    s = adb("shell", "wm", "size").decode(errors="replace")
    m = re.search(r"(?:Physical|Override) size:\s*(\d+)x(\d+)", s)
    if not m:
        raise RuntimeError("Could not determine emulator screen dimensions.")
    return int(m.group(1)), int(m.group(2))

def capture(path):
    data = adb("exec-out", "screencap", "-p")
    if not data or len(data) > MAX_IMAGE_BYTES:
        raise RuntimeError("Screenshot was empty or exceeded the size limit.")
    path.write_bytes(data)
    return data

def ask_gemini(png, history):
    prompt = SYSTEM + "\n\nObjective: explore Starling Preview launcher UI only; do not launch Minecraft gameplay.\nActions already taken:\n" + ("\n".join(history[-12:]) if history else "(none)")
    body = {"contents":[{"role":"user","parts":[
        {"text":prompt},
        {"inline_data":{"mime_type":"image/png","data":base64.b64encode(png).decode("ascii")}}
    ]}],"generationConfig":{"temperature":0.1,"responseMimeType":"application/json"}}
    req = urllib.request.Request(API_URL, data=json.dumps(body).encode(),
        headers={"Content-Type":"application/json","x-goog-api-key":os.environ["GEMINI_API_KEY"]}, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=45) as response:
            payload = json.loads(response.read().decode())
    except urllib.error.HTTPError as e:
        raise RuntimeError(f"Gemini API HTTP {e.code}: {e.read(1000).decode(errors='replace')}") from None
    except urllib.error.URLError as e:
        raise RuntimeError(f"Gemini API connection failed: {e.reason}") from None
    try:
        text = payload["candidates"][0]["content"]["parts"][0]["text"].strip()
        text = re.sub(r"^\x60{3}(?:json)?\s*|\s*\x60{3}$", "", text)
        result = json.loads(text)
    except (KeyError, IndexError, TypeError, json.JSONDecodeError):
        raise RuntimeError("Gemini response was not valid JSON.") from None
    if not isinstance(result, dict):
        raise RuntimeError("Gemini action was not a JSON object.")
    return result

def act(a, w, h):
    name = a.get("action")
    reason = str(a.get("reason", ""))[:160]
    if name == "tap":
        x=max(0,min(w-1,round(float(a["x"])*w))); y=max(0,min(h-1,round(float(a["y"])*h)))
        adb("shell","input","tap",str(x),str(y))
        return f"tap({x},{y}) — {reason}"
    if name == "swipe":
        x1=max(0,min(w-1,round(float(a["x"])*w))); y1=max(0,min(h-1,round(float(a["y"])*h)))
        x2=max(0,min(w-1,round(float(a["end_x"])*w))); y2=max(0,min(h-1,round(float(a["end_y"])*h)))
        d=max(100,min(1200,int(a.get("duration_ms",350))))
        adb("shell","input","swipe",str(x1),str(y1),str(x2),str(y2),str(d))
        return f"swipe({x1},{y1}->{x2},{y2},{d}ms) — {reason}"
    if name == "back":
        adb("shell","input","keyevent","4"); return "back — " + reason
    if name == "wait":
        time.sleep(2); return "wait — " + reason
    if name == "finish":
        return "finish — " + str(a.get("summary",reason))[:300]
    raise RuntimeError(f"Unsupported Gemini action: {name!r}")

def main():
    if not os.environ.get("GEMINI_API_KEY"):
        print("GEMINI_API_KEY unavailable; Gemini UI test skipped.")
        return 0
    OUT.mkdir(parents=True, exist_ok=True)
    history=[]; shots=[]; status="completed"; summary="Stopped at the action limit."
    last_screen_hash=None; last_action=None
    try:
        installed=adb("shell","pm","list","packages",PACKAGE).decode(errors="replace")
        if f"package:{PACKAGE}" not in installed:
            raise RuntimeError("Starling Preview is not installed on the emulator.")
        w,h=screen_size(); start=time.monotonic()
        for step in range(1,MAX_STEPS+1):
            if time.monotonic()-start > TIME_BUDGET:
                summary="Stopped at the four-minute time limit."; break
            path=OUT/f"screen-{step:02d}.png"; png=capture(path); shots.append(str(path))
            screen_hash=hashlib.sha256(png).hexdigest()
            if screen_hash==last_screen_hash and last_action and last_action.get("action") in ("tap","swipe","back"):
                summary="Stopped because the previous interaction did not change the screen."
                break
            action=ask_gemini(png,history)
            if last_action and action.get("action")=="tap" and last_action.get("action")=="tap":
                try:
                    repeated=(abs(float(action["x"])-float(last_action["x"]))<=0.025
                              and abs(float(action["y"])-float(last_action["y"]))<=0.025)
                except (KeyError,TypeError,ValueError):
                    repeated=False
                if repeated:
                    history.append(f"{step}. skipped repeated tap target — no screen progress")
                    summary="Stopped because Gemini selected the same tap target repeatedly."
                    break
            line=act(action,w,h); history.append(f"{step}. {line}")
            print(f"[Gemini UI test] {step}/{MAX_STEPS}: {line}",flush=True)
            last_screen_hash=screen_hash; last_action=action
            if action.get("action")=="finish":
                summary=str(action.get("summary",action.get("reason","Finished.")))[:500]; break
            time.sleep(1)
    except Exception as e:
        status="error"; summary=str(e)[:1000]
        print(f"::error::Gemini UI test stopped: {summary}",flush=True)
    finally:
        logs=cmd(["adb","logcat","-d","-t","3000"],timeout=30,check=False)
        (OUT/"logcat.txt").write_bytes(logs)
        report={"status":status,"summary":summary,"actions":history,"screenshots":shots}
        (OUT/"actions.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
        (OUT/"report.txt").write_text("Status: "+status+"\nSummary: "+summary+"\n"+"\n".join(history)+"\n",encoding="utf-8")
    return 1 if status=="error" else 0

if __name__=="__main__":
    sys.exit(main())
