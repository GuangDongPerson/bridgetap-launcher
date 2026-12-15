"""Does the glass picker open? Compare the island rotation select against a settings select.

The first attempt clicked a select that was scrolled out of the viewport, so the event landed on
nothing. This scrolls the target into view first, and also clicks a settings select as a control:
if neither opens, the harness is at fault, not the media page.
"""
import gzip
import json
import os
import shutil
import subprocess
import time
import urllib.request

import websocket

EXE = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1\Xelun-Launcher-Rust\dist\Xelun-Launcher-2.4.0-test.1\Xelun.exe'
PORT = 9435
PROFILE = r'C:\tmp\bt-smoke-picker2'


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

    def click_at(self, x, y):
        for kind in ('mouseMoved', 'mousePressed', 'mouseReleased'):
            self.call('Input.dispatchMouseEvent', {
                'type': kind, 'x': x, 'y': y, 'button': 'left', 'clickCount': 1,
            })
            time.sleep(0.05)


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


def probe(page, selector):
    page.eval("(()=>{const s=document.querySelector(%s); if(s) s.scrollIntoView({block:'center'});})()" % json.dumps(selector))
    time.sleep(0.4)
    box = page.eval("""(()=>{
      const s = document.querySelector(%s);
      if (!s) return null;
      const r = s.getBoundingClientRect();
      return { x: Math.round(r.x + r.width/2), y: Math.round(r.y + r.height/2),
               visible: r.top >= 0 && r.bottom <= innerHeight, w: Math.round(r.width) };
    })()""" % json.dumps(selector))
    if not box:
        return {'missing': selector}
    page.click_at(box['x'], box['y'])
    time.sleep(0.4)
    state = page.eval("""(()=>{
      const s = document.querySelector(%s);
      const p = getComputedStyle(s, '::picker(select)');
      return { open: s.matches(':open'), display: p.display, opacity: p.opacity,
               radius: p.borderRadius, backdrop: p.backdropFilter.slice(0, 28) };
    })()""" % json.dumps(selector))
    state.update({'box': box})
    page.eval("document.querySelector(%s).blur()" % json.dumps(selector))
    time.sleep(0.3)
    state['afterBlur'] = page.eval("(()=>{const s=document.querySelector(%s);return {open:s.matches(':open'), display:getComputedStyle(s,'::picker(select)').display};})()" % json.dumps(selector))
    return state


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    islands = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data', 'islands')
    os.makedirs(islands, exist_ok=True)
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
        out = {}

        # Control: a settings select, which already had the glass treatment before this change.
        page.eval("document.querySelector('[data-view=\"settings\"]').click()")
        time.sleep(1.2)
        out['settingsSelect'] = probe(page, '#appSettingsBody select.select')

        page.eval("document.querySelector('[data-view=\"islands\"]').click()")
        time.sleep(1.4)
        out['islandSelect'] = probe(page, '#viewIslands select.media__select')

        print(json.dumps(out, ensure_ascii=False, indent=2))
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
