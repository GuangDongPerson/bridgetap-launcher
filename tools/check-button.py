"""One question, answered with pixels and numbers from the same instant.

Is the dark-theme launch button actually sitting at `--glass-surface` while disabled, or is the
screenshot from the previous run telling the truth and the computed-style read lying? Both values are
captured after the transition is frozen, so they cannot disagree about *when* they were taken.
"""
import base64
import json
import os
import subprocess
import time
import urllib.request

import websocket

ROOT = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1'
WORK = r'C:\tmp\bt-workbench-run'
EXE = os.path.join(WORK, 'Xelun.exe')
PORT = 9471
PROFILE = r'C:\tmp\bt-btncheck'
OUT = r'C:\tmp\bt-workbench-shots\button-dark.png'


def cdp(ws, method, params=None, id_=1):
    ws.send(json.dumps({'id': id_, 'method': method, 'params': params or {}}))
    while True:
        msg = json.loads(ws.recv())
        if msg.get('id') == id_:
            return msg


SETUP = """(() => {
  document.documentElement.dataset.theme = 'dark';
  const btn = document.querySelector('.btn--primary');
  btn.style.transition = 'none';
  btn.disabled = true;
  void btn.offsetWidth;
  const s = getComputedStyle(btn);
  return JSON.stringify({
    disabled: btn.disabled,
    matches: btn.matches(':disabled'),
    bg: s.backgroundColor,
    color: s.color,
    blur: s.backdropFilter,
    shadow: s.boxShadow.slice(0, 60),
    btnBgToken: s.getPropertyValue('--btn-bg').trim()
  });
})()"""


def main():
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'local')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark'}, fh)
    env = dict(os.environ)
    env['APPDATA'] = roaming
    env['LOCALAPPDATA'] = local
    env['XELUN_DEBUG_PORT'] = str(PORT)
    proc = subprocess.Popen([EXE], cwd=WORK, env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        ws_url = None
        for _ in range(40):
            time.sleep(0.5)
            try:
                pages = json.load(urllib.request.urlopen('http://127.0.0.1:%d/json' % PORT, timeout=1))
            except Exception:
                continue
            for page in pages:
                if page.get('type') == 'page' and page.get('webSocketDebuggerUrl'):
                    ws_url = page['webSocketDebuggerUrl']
                    break
            if ws_url:
                break
        if not ws_url:
            raise SystemExit('no CDP page')
        ws = websocket.create_connection(ws_url, timeout=30)
        cdp(ws, 'Page.enable', id_=1)
        time.sleep(1.5)
        out = cdp(ws, 'Runtime.evaluate', {'expression': SETUP, 'returnByValue': True}, id_=2)
        print('read at shutter:', out['result']['result'].get('value'))
        time.sleep(1.0)
        out = cdp(ws, 'Runtime.evaluate', {'expression': SETUP, 'returnByValue': True}, id_=3)
        print('read one second later:', out['result']['result'].get('value'))
        shot = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=4)
        with open(OUT, 'wb') as fh:
            fh.write(base64.b64decode(shot['result']['data']))
        print('saved', OUT)
        ws.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except Exception:
            proc.kill()


if __name__ == '__main__':
    main()
