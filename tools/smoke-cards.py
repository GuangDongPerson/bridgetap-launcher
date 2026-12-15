"""Render the two media pages against real files and read what they painted.

Launching with an empty folder only proves the empty state. This puts a recording and two islands
into the isolated profile first, so the card layout, the stats line, the star and the rotation
picker are all exercised — the picker in particular, because it now carries `.select` and the glass
popup depends on that class actually landing on the element.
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
PORT = 9433
PROFILE = r'C:\tmp\bt-smoke-cards'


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


def write_replay(path, name):
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('metadata.properties',
                   'status=SUCCESS\ntime=6.62\njumps=7\nserver=Hypixel: Bridge\n'
                   'created=1765400000000\nprotected=false\nformat=1\n')
        z.writestr('recording.btr', bytes(range(64)))


def write_island(path):
    with gzip.open(path, 'wb') as fh:
        fh.write(b'island payload' * 8)


def prepare():
    data = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data')
    replays = os.path.join(data, 'replays')
    islands = os.path.join(data, 'islands')
    defaults = os.path.join(islands, 'defaults')
    for d in (replays, islands, defaults):
        os.makedirs(d, exist_ok=True)
    write_replay(os.path.join(replays, 'Best run 6.62.btreplay'), 'Best run')
    write_replay(os.path.join(replays, 'Run 2.btreplay'), 'Run 2')
    write_island(os.path.join(islands, 'My island.btisland'))
    write_island(os.path.join(defaults, 'Default.btisland'))


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    prepare()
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

        page.eval("document.querySelector('[data-view=\"replays\"]').click()")
        time.sleep(1.4)
        out['replays'] = page.eval("""(()=>{
          const v = document.getElementById('viewReplays');
          const cards = [...v.querySelectorAll('.media__card')];
          return {
            count: cards.length,
            first: cards[0] ? {
              title: (cards[0].querySelector('.pcard__name')||{}).textContent,
              meta: (cards[0].querySelector('.media__meta')||{}).textContent,
              stats: [...cards[0].querySelectorAll('.media__stats > *')].map(n=>[n.className, n.textContent]),
              buttons: [...cards[0].querySelectorAll('.media__tools button')].map(b=>[b.textContent, b.disabled]),
              star: (cards[0].querySelector('.media__star')||{}).textContent,
              cardBg: getComputedStyle(cards[0]).backgroundImage.slice(0, 24),
              cardBlur: getComputedStyle(cards[0]).backdropFilter
            } : null,
            searchStyled: (()=>{ const s=v.querySelector('.media__search'); if(!s) return null;
              const cs=getComputedStyle(s); return {radius: cs.borderRadius, shadow: cs.boxShadow.slice(0,40)}; })()
          }})()""")

        page.eval("document.querySelector('[data-view=\"islands\"]').click()")
        time.sleep(1.4)
        out['islands'] = page.eval("""(()=>{
          const v = document.getElementById('viewIslands');
          const cards = [...v.querySelectorAll('.media__card')];
          const sel = v.querySelector('select.media__select');
          return {
            count: cards.length,
            names: cards.map(c => (c.querySelector('.pcard__name')||{}).textContent),
            builtinBadges: [...v.querySelectorAll('.pbadge')].map(b=>b.textContent),
            select: sel ? {
              classes: sel.className,
              appearance: getComputedStyle(sel).appearance,
              options: [...sel.options].map(o=>o.text),
              hasSelectRules: getComputedStyle(sel).borderRadius
            } : null,
            deleteButtons: [...v.querySelectorAll('.media__tools button')].map(b=>b.textContent)
          }})()""")

        # Open the picker to prove the glass panel is reachable (base-select in effect).
        out['picker'] = page.eval("""(async()=>{
          const sel = document.querySelector('#viewIslands select.media__select');
          if (!sel) return 'no select';
          sel.focus();
          sel.click();
          await new Promise(r=>setTimeout(r,260));
          const open = sel.matches(':open');
          const picker = getComputedStyle(sel, '::picker(select)');
          sel.blur();
          return { open, display: picker.display, opacity: picker.opacity,
                   backdrop: picker.backdropFilter.slice(0,30), radius: picker.borderRadius };
        })()""")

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
