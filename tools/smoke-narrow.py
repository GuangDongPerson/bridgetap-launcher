"""Measure the tab bar at the window's minimum width (940 px), in both languages.

The 7-tab bar is the only part of this change that can overflow silently: `.segmented` is
inline-flex with no wrap, so a too-wide row would push the process counter off the edge rather than
move to a second line. Emulation is enough to prove the layout — it changes the viewport the same
way resizing the window does, without needing the window manager.
"""
import json
import os
import shutil
import subprocess
import time
import urllib.request

import websocket

EXE = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1\Xelun-Launcher-Rust\dist\Xelun-Launcher-2.4.0-test.1\Xelun.exe'
PORT = 9432
PROFILE = r'C:\tmp\bt-smoke-narrow'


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


def measure(page, width):
    page.call('Emulation.setDeviceMetricsOverride', {
        'width': width, 'height': 620, 'deviceScaleFactor': 1, 'mobile': False,
    })
    time.sleep(0.6)
    return page.eval("""(()=>{
      const bar = document.querySelector('.toolbar');
      const seg = document.querySelector('.segmented');
      const right = document.getElementById('toolbarStats');
      const items = [...document.querySelectorAll('.segmented__item')];
      return {
        viewport: innerWidth,
        barScroll: bar.scrollWidth, barClient: bar.clientWidth,
        segWidth: Math.round(seg.getBoundingClientRect().width),
        rightVisible: getComputedStyle(right).display !== 'none',
        rightWidth: Math.round(right.getBoundingClientRect().width) || 0,
        lastTabRight: Math.round(items[items.length-1].getBoundingClientRect().right),
        barRight: Math.round(bar.getBoundingClientRect().right),
        wrapped: items.some(i => i.getBoundingClientRect().height > 30)
      }})()""")


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    os.makedirs(os.path.join(PROFILE, 'appdata'), exist_ok=True)
    os.makedirs(os.path.join(PROFILE, 'localappdata'), exist_ok=True)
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
        for width in (940, 1000, 1180):
            out['zh@%d' % width] = measure(page, width)
        # switch to English, then measure again at the minimum width
        page.eval("document.querySelector('[data-view=\"settings\"]').click()")
        time.sleep(0.8)
        page.eval("""(async()=>{
          const s = [...document.querySelectorAll('#appSettingsBody select')]
            .find(n=>[...n.options].some(o=>o.value==='en'));
          if (s) { s.value='en'; s.dispatchEvent(new Event('change',{bubbles:true})); }
        })()""")
        time.sleep(1.6)
        for width in (940, 1000, 1180):
            out['en@%d' % width] = measure(page, width)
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
