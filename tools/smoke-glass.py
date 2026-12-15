"""Read the glass surfaces in both themes over CDP, after dismissing onboarding.

The numbers are read from getComputedStyle rather than eyeballed from a screenshot: a screenshot
tells you a panel is "a bit grey", the computed value tells you it is rgba(255,255,255,0.94) on a
#f3f3f5 page, which is the only way to know whether the step is the same one WeChat uses.
"""
import base64
import json
import os
import shutil
import subprocess
import time
import urllib.request

import websocket

DIST = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1\Xelun-Launcher-Rust\dist\Xelun-Launcher-2.4.0-test.3'
BUILT = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1\Xelun-Launcher-Rust\target\release\xelun-launcher.exe'
WORK = os.path.join('C:/tmp', 'bt-glass-run')
EXE = os.path.join(WORK, 'Xelun.exe')
PORT = 9439
PROFILE = r'C:\tmp\bt-glass'
OUT = r'C:\tmp\bt-glass-shots'

READ = """(() => {
  const cs = getComputedStyle;
  const pick = (sel) => {
    const n = document.querySelector(sel);
    if (!n) return null;
    const s = cs(n);
    return {
      bg: s.backgroundColor,
      img: s.backgroundImage === 'none' ? 'none' : s.backgroundImage.slice(0, 58),
      shadow: s.boxShadow === 'none' ? 'none' : s.boxShadow.slice(0, 74),
      color: s.color
    };
  };
  return {
    theme: document.documentElement.dataset.theme || '(unset)',
    view: document.body.dataset.view || '(none)',
    seg: pick('.segmented'),
    track: pick('.segmented__track'),
    card: pick('.card') || pick('.pcard'),
    chip: pick('.chip'),
    ghost: pick('.ghost'),
    select: pick('.select'),
    switchOn: pick('.switch[aria-checked="true"]'),
    panel: pick('.panel'),
    input: pick('.text__input')
  };
})()"""

SKIP = """(async () => {
  const wait = (ms) => new Promise(r => setTimeout(r, ms));
  const byText = (re) => [...document.querySelectorAll('button')].filter(b => re.test(b.textContent || ''));
  const skip = byText(/跳过|Skip/i)[0];
  if (skip) { skip.click(); await wait(700); }
  const modal = document.querySelector('.modal, .modal__card');
  if (modal) {
    const ok = [...modal.querySelectorAll('button')].filter(b => /跳过|Skip|确定|确认|OK/i.test(b.textContent || '')).pop();
    if (ok) { ok.click(); await wait(1200); }
  }
  return {
    leftOnboarding: !document.querySelector('.onboard'),
    modalStill: !!document.querySelector('.modal'),
    view: document.body.dataset.view || '(none)'
  };
})()"""


class Page:
    def __init__(self, url):
        self.ws = websocket.create_connection(url, timeout=20)
        self.id = 0

    def call(self, method, params=None):
        self.id += 1
        self.ws.send(json.dumps({'id': self.id, 'method': method, 'params': params or {}}))
        while True:
            msg = json.loads(self.ws.recv())
            if msg.get('id') == self.id:
                if 'error' in msg:
                    raise RuntimeError(msg['error'])
                return msg.get('result', {})

    def eval(self, expr):
        r = self.call('Runtime.evaluate', {
            'expression': expr, 'returnByValue': True, 'awaitPromise': True})
        if r.get('exceptionDetails'):
            raise RuntimeError(json.dumps(r['exceptionDetails'])[:400])
        return r['result'].get('value')

    def shot(self, path):
        data = self.call('Page.captureScreenshot', {'format': 'png'})['data']
        with open(path, 'wb') as fh:
            fh.write(base64.b64decode(data))


def wait_target(port, seconds=40):
    deadline = time.time() + seconds
    while time.time() < deadline:
        try:
            with urllib.request.urlopen('http://127.0.0.1:%d/json/list' % port, timeout=2) as fh:
                pages = [p for p in json.load(fh) if p.get('type') == 'page']
            if pages:
                return pages[0]['webSocketDebuggerUrl']
        except Exception:
            pass
        time.sleep(0.5)
    raise SystemExit('no CDP target after %ss' % seconds)


def main():
    # Run from a throwaway copy: a test build must never overwrite a shipped dist folder.
    shutil.rmtree(WORK, ignore_errors=True)
    shutil.copytree(DIST, WORK)
    shutil.copy2(BUILT, EXE)
    shutil.rmtree(PROFILE, ignore_errors=True)
    shutil.rmtree(OUT, ignore_errors=True)
    os.makedirs(os.path.join(PROFILE, 'appdata'), exist_ok=True)
    os.makedirs(os.path.join(PROFILE, 'localappdata'), exist_ok=True)
    os.makedirs(OUT, exist_ok=True)
    env = dict(os.environ)
    env['APPDATA'] = os.path.join(PROFILE, 'appdata')
    env['LOCALAPPDATA'] = os.path.join(PROFILE, 'localappdata')
    env['XELUN_DEBUG_PORT'] = str(PORT)
    proc = subprocess.Popen([EXE], env=env, cwd=WORK, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        page = Page(wait_target(PORT))
        page.call('Runtime.enable')
        page.call('Page.enable')
        time.sleep(2.8)

        report = {'skip': page.eval(SKIP)}
        time.sleep(0.8)

        for theme in ('light', 'dark'):
            page.eval("document.documentElement.dataset.theme='%s'" % theme)
            time.sleep(0.6)
            page.eval("document.querySelector('[data-view=\"connect\"]') && document.querySelector('[data-view=\"connect\"]').click()")
            time.sleep(0.9)
            report[theme + 'Connect'] = page.eval(READ)
            page.shot(os.path.join(OUT, theme + '-connect.png'))
            page.eval("document.querySelector('[data-view=\"plugins\"]').click()")
            time.sleep(1.1)
            report[theme + 'Plugins'] = page.eval(READ)
            page.shot(os.path.join(OUT, theme + '-plugins.png'))
            page.eval("document.querySelector('[data-view=\"settings\"]').click()")
            time.sleep(1.2)
            report[theme + 'Settings'] = page.eval(READ)
            page.shot(os.path.join(OUT, theme + '-settings.png'))

        print(json.dumps(report, indent=2, ensure_ascii=False))
        print('shots in', OUT)
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=8)
        except Exception:
            proc.kill()


if __name__ == '__main__':
    main()
