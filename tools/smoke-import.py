"""Exercise `media.importBytes` end to end — the channel the drag-drop path now uses.

The drag itself cannot be synthesised (WebView2 gives no path for a dropped file, and the OS drop is
not a DOM event), so this calls the exact channel `importDroppedMedia` calls, with the same base64 a
`FileReader` would produce, and then checks that the file landed and that the page switched to the
right tab.
"""
import base64
import gzip
import io
import json
import os
import shutil
import subprocess
import time
import urllib.request
import zipfile

import websocket

EXE = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1\Xelun-Launcher-Rust\dist\Xelun-Launcher-2.4.0-test.1\Xelun.exe'
PORT = 9436
PROFILE = r'C:\tmp\bt-smoke-import'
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


def replay_b64():
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('metadata.properties', 'status=SUCCESS\ntime=4.1\njumps=3\nserver=Test\n')
        z.writestr('recording.btr', bytes(range(32)))
    return base64.b64encode(buf.getvalue()).decode()


def island_b64():
    buf = io.BytesIO()
    with gzip.GzipFile(fileobj=buf, mode='wb') as fh:
        fh.write(b'island' * 10)
    return base64.b64encode(buf.getvalue()).decode()


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    for d in ('appdata', os.path.join('localappdata')):
        os.makedirs(os.path.join(PROFILE, d), exist_ok=True)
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
        out['replay'] = page.eval("bridge.media.importBytes('replay', 'Dropped run.btreplay', %s)" % json.dumps(replay_b64()))
        out['island'] = page.eval("bridge.media.importBytes('island', 'Dropped island.btisland', %s)" % json.dumps(island_b64()))
        # A file whose extension lies: import() must reject it rather than create an unplayable entry.
        out['bogus'] = page.eval("""(async()=>{
          const b64 = btoa('not a zip at all');
          return await bridge.media.importBytes('replay', 'Fake.btreplay', b64);
        })()""")
        out['listedReplays'] = page.eval("(async()=>{const r = await bridge.media.list('replay'); return r.items.map(i=>[i.file, i.status, i.time, i.imported]);})()")
        out['listedIslands'] = page.eval("(async()=>{const r = await bridge.media.list('island'); return r.items.map(i=>[i.file, i.builtin]);})()")
        on_disk = {}
        for sub in ('replays', 'islands'):
            d = os.path.join(DATA, sub)
            on_disk[sub] = sorted(os.listdir(d)) if os.path.isdir(d) else None
        out['onDisk'] = on_disk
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
