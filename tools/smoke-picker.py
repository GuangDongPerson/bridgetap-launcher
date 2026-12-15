"""Prove the rotation picker actually opens with a real (trusted) click.

`element.click()` from a script does not count as a user gesture, so `<select>` stays closed and the
`:open` state never appears — which is exactly the false negative to avoid here. A CDP mouse event
is trusted, so the picker opens the same way it does for a real click.
"""
import json
import os
import shutil
import subprocess
import time
import urllib.request
import zipfile

import websocket

EXE = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1\Xelun-Launcher-Rust\dist\Xelun-Launcher-2.4.0-test.1\Xelun.exe'
PORT = 9434
PROFILE = r'C:\tmp\bt-smoke-picker'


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
        r = self.call('Runtime.evaluate', {'expression': expr, 'returnByValue': True, 'awaitPromise': True})
        if r.get('exceptionDetails'):
            raise RuntimeError(json.dumps(r['exceptionDetails'])[:400])
        return r['result'].get('value')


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
    raise SystemExit('no CDP target')


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    islands = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data', 'islands')
    os.makedirs(islands, exist_ok=True)
    import gzip
    with gzip.open(os.path.join(islands, 'My island.btisland'), 'wb') as fh:
        fh.write(b'x' * 64)
    os.makedirs(os.path.join(PROFILE, 'appdata'), exist_ok=True)
    env = dict(os.environ)
    env['APPDATA'] = os.path.join(PROFILE, 'appdata')
    env['LOCALAPPDATA'] = os.path.join(PROFILE, 'localappdata')
    env['XELUN_DEBUG_PORT'] = str(PORT)
    proc = subprocess.Popen([EXE], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        page = Page(wait_target(PORT))
        page.call('Runtime.enable')
        time.sleep(2.5)
        page.eval("document.querySelector('[data-view=\"islands\"]').click()")
        time.sleep(1.4)
        box = page.eval("""(()=>{
          const sel = document.querySelector('#viewIslands select.media__select');
          if (!sel) return null;
          const r = sel.getBoundingClientRect();
          return { x: Math.round(r.x + r.width/2), y: Math.round(r.y + r.height/2) };
        })()""")
        if not box:
            raise SystemExit('no rotation select')
        for kind in ('mousePressed', 'mouseReleased'):
            page.call('Input.dispatchMouseEvent', {
                'type': kind, 'x': box['x'], 'y': box['y'],
                'button': 'left', 'clickCount': 1,
            })
        time.sleep(0.35)
        state = page.eval("""(()=>{
          const sel = document.querySelector('#viewIslands select.media__select');
          const p = getComputedStyle(sel, '::picker(select)');
          return { open: sel.matches(':open'), display: p.display, opacity: p.opacity,
                   transform: p.transform, overlay: p.overlay,
                   transition: p.transitionDuration, radius: p.borderRadius,
                   backdrop: p.backdropFilter };
        })()""")
        print(json.dumps(state, ensure_ascii=False, indent=2))
        # Close again and confirm it animates back out.
        page.eval("document.querySelector('#viewIslands select.media__select').blur()")
        time.sleep(0.3)
        closed = page.eval("""(()=>{
          const sel = document.querySelector('#viewIslands select.media__select');
          const p = getComputedStyle(sel, '::picker(select)');
          return { open: sel.matches(':open'), display: p.display, opacity: p.opacity };
        })()""")
        print('after close:', json.dumps(closed, ensure_ascii=False))
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=8)
        except Exception:
            proc.kill()
        time.sleep(1.0)
        subprocess.run(['taskkill', '/F', '/IM', 'Xelun.exe'], capture_output=True)


if __name__ == '__main__':
    main()
