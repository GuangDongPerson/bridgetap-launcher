"""Final checks on the media pages: language repaint, per-kind search, and the empty/missing state.

Two of these are the regressions this work had to avoid: a language switch that leaves the page in
the old language (the 2.3.1 fix must survive), and a search string that leaks from the replays page
into the islands page (which has no search box at all).
"""
import gzip
import json
import os
import shutil
import subprocess
import time
import urllib.request
import zipfile

import websocket

EXE = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1\Xelun-Launcher-Rust\dist\Xelun-Launcher-2.4.0-test.1\Xelun.exe'
PORT = 9437
PROFILE = r'C:\tmp\bt-smoke-final'
DATA = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data')


class Page:
    def __init__(self, url):
        self.ws = websocket.create_connection(url, timeout=25)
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


def die():
    time.sleep(1.0)
    subprocess.run(['taskkill', '/F', '/IM', 'Xelun.exe'], capture_output=True)


def launch(tag):
    shutil.rmtree(PROFILE, ignore_errors=True)
    for d in ('appdata', 'localappdata'):
        os.makedirs(os.path.join(PROFILE, d), exist_ok=True)
    if tag == 'files':
        for sub in ('replays', 'islands'):
            os.makedirs(os.path.join(DATA, sub), exist_ok=True)
        with zipfile.ZipFile(os.path.join(DATA, 'replays', 'Alpha.btreplay'), 'w') as z:
            z.writestr('metadata.properties', 'status=SUCCESS\ntime=5.0\n')
            z.writestr('recording.btr', b'x')
        with zipfile.ZipFile(os.path.join(DATA, 'replays', 'Beta.btreplay'), 'w') as z:
            z.writestr('metadata.properties', 'status=FAILED\ntime=2.0\n')
            z.writestr('recording.btr', b'y')
        with gzip.open(os.path.join(DATA, 'islands', 'Island One.btisland'), 'wb') as fh:
            fh.write(b'z' * 32)
    env = dict(os.environ)
    env['APPDATA'] = os.path.join(PROFILE, 'appdata')
    env['LOCALAPPDATA'] = os.path.join(PROFILE, 'localappdata')
    env['XELUN_DEBUG_PORT'] = str(PORT)
    return subprocess.Popen([EXE], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def main():
    proc = launch('files')
    try:
        page = Page(wait_target(PORT))
        page.call('Runtime.enable')
        time.sleep(2.5)
        out = {}

        page.eval("document.querySelector('[data-view=\"replays\"]').click()")
        time.sleep(1.4)
        out['start'] = page.eval("""(()=>{
          const v = document.getElementById('viewReplays');
          return { count: v.querySelectorAll('.media__card').length,
                   names: [...v.querySelectorAll('.pcard__name')].map(n=>n.textContent),
                   hasSearch: !!v.querySelector('.media__search') };
        })()""")

        # Filter to one card, then visit the islands page: the island must NOT be filtered out.
        page.eval("""(()=>{
          const s = document.querySelector('#viewReplays .media__search');
          s.value = 'Alpha';
          s.dispatchEvent(new Event('input', { bubbles: true }));
        })()""")
        time.sleep(0.7)
        out['filtered'] = page.eval("[...document.querySelectorAll('#viewReplays .pcard__name')].map(n=>n.textContent)")

        page.eval("document.querySelector('[data-view=\"islands\"]').click()")
        time.sleep(1.2)
        out['islandsAfterSearch'] = page.eval("""(()=>({
          cards: [...document.querySelectorAll('#viewIslands .pcard__name')].map(n=>n.textContent),
          hasSearch: !!document.querySelector('#viewIslands .media__search')
        }))()""")

        # Back to replays: the query should still be there and still applied.
        page.eval("document.querySelector('[data-view=\"replays\"]').click()")
        time.sleep(1.2)
        out['replaysAgain'] = page.eval("""(()=>({
          value: (document.querySelector('#viewReplays .media__search')||{}).value,
          cards: [...document.querySelectorAll('#viewReplays .pcard__name')].map(n=>n.textContent)
        }))()""")

        # Language switch while the replays page is open: in-place repaint, no reload.
        page.eval("window.__alive = 1")
        page.eval("""(async()=>{
          await window.bridge.writeAppSettings({ appLanguage: 'en' });
        })()""")
        time.sleep(0.4)
        page.eval("""(async()=>{
          // The same path the settings page uses: persist, then repaint in place.
          const mod = await import('./scripts/i18n.js');
          await mod.initI18n('en');
        })()""")
        # Use the real UI path instead of hand-driving modules: click the tab then the select.
        page.eval("document.querySelector('[data-view=\"settings\"]').click()")
        time.sleep(1.0)
        out['switched'] = page.eval("""(async()=>{
          const s = [...document.querySelectorAll('#appSettingsBody select')]
            .find(n => [...n.options].some(o => o.value === 'en'));
          if (!s) return 'no select';
          s.value = 'en';
          s.dispatchEvent(new Event('change', { bubbles: true }));
          return 'ok';
        })()""")
        time.sleep(1.8)
        out['afterLang'] = page.eval("[window.__alive, document.documentElement.lang, document.getElementById('pageHeadline').textContent]")
        page.eval("document.querySelector('[data-view=\"replays\"]').click()")
        time.sleep(1.4)
        out['replaysEn'] = page.eval("""(()=>({
          headline: document.getElementById('pageHeadline').textContent,
          search: (document.querySelector('#viewReplays .media__search')||{}).placeholder,
          buttons: [...document.querySelectorAll('#viewReplays .media__tools button')].map(b=>b.textContent).slice(0,3),
          rawKeys: [...document.querySelectorAll('#viewReplays *')].map(n=>n.textContent).filter(s=>/^media\\./.test(s||'')).length
        }))()""")
        out['timerRunning'] = page.eval("!!window.__btProbe")
        print(json.dumps(out, ensure_ascii=False, indent=2))
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=8)
        except Exception:
            proc.kill()
        die()

    # Second run: no plugin folder at all -> the "not installed" state.
    proc = launch('empty')
    try:
        page = Page(wait_target(PORT))
        page.call('Runtime.enable')
        time.sleep(2.5)
        page.eval("document.querySelector('[data-view=\"replays\"]').click()")
        time.sleep(1.4)
        print('no-plugin:', json.dumps(page.eval("""(()=>{
          const v = document.getElementById('viewReplays');
          return { title: (v.querySelector('.plugins__emptyTitle')||{}).textContent,
                   desc: (v.querySelector('.plugins__emptyHint')||{}).textContent };
        })()"""), ensure_ascii=False))
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=8)
        except Exception:
            proc.kill()
        die()


if __name__ == '__main__':
    main()
