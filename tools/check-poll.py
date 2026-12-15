"""Prove the four-second refresh no longer rebuilds an unchanged list.

Marks a card's DOM node, waits across two ticks, and checks whether the mark survived. A surviving
mark means the node was never replaced - which is the whole fix: the native `<select>` popup is
anchored to that node, so as long as the node is not replaced the popup cannot be closed by the
timer.

It then flips the payload (adds a replay file on disk) and waits again, to confirm the list still
does refresh when it should.
"""
import base64
import json
import os
import shutil
import subprocess
import time
import urllib.request
import zipfile

import websocket

ROOT = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1'
WORK = r'C:\tmp\bt-workbench-run'
EXE = os.path.join(WORK, 'Xelun.exe')
PORT = 9511
PROFILE = r'C:\tmp\bt-poll'
OUT = r'C:\tmp\bt-poll-shots'

MARK = "(() => { const c = document.querySelector('.media__card'); if (!c) return 'no card'; c.dataset.pollProbe = 'kept'; return 'marked'; })()"
CHECK = "(() => { const c = document.querySelector('.media__card'); return c && c.dataset.pollProbe === 'kept' ? 'survived' : 'rebuilt'; })()"


def write_replay(path):
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('metadata.properties',
                   'status=SUCCESS\ntime=6.62\njumps=7\nserver=Hypixel: Bridge\n'
                   'created=1765400000000\nprotected=false\nformat=1\n')
        z.writestr('recording.btr', bytes(range(64)))


def cdp(ws, method, params=None, id_=1):
    ws.send(json.dumps({'id': id_, 'method': method, 'params': params or {}}))
    while True:
        msg = json.loads(ws.recv())
        if msg.get('id') == id_:
            return msg


def ev(ws, expr, id_=10):
    out = cdp(ws, 'Runtime.evaluate', {'expression': expr, 'returnByValue': True}, id_=id_)
    return out['result']['result'].get('value')


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    os.makedirs(OUT, exist_ok=True)
    data = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data')
    replays = os.path.join(data, 'replays')
    os.makedirs(replays, exist_ok=True)
    write_replay(os.path.join(replays, 'Best run 6.62.btreplay'))
    write_replay(os.path.join(replays, 'Run 2.btreplay'))

    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark'}, fh)
    shutil.rmtree(os.path.join(WORK, 'i18n'), ignore_errors=True)
    shutil.copytree(os.path.join(ROOT, r'Xelun-Launcher-Rust\assets\i18n'), os.path.join(WORK, 'i18n'))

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
        time.sleep(1.6)
        cdp(ws, 'Emulation.setDeviceMetricsOverride',
            {'width': 1080, 'height': 700, 'deviceScaleFactor': 1, 'mobile': False}, id_=2)
        ev(ws, "document.querySelectorAll('*').forEach(n=>n.style.transition='none'); 'ok'")
        ev(ws, "document.querySelector('.segmented__item[data-view=\"replays\"]').click(); 'ok'", id_=11)
        time.sleep(1.5)

        print('mark card          :', ev(ws, MARK, id_=12))
        print('waiting 9s (two ticks of the 4s timer) ...')
        time.sleep(9)
        print('after idle ticks   :', ev(ws, CHECK, id_=13))

        # change the payload: a new file appears on disk
        write_replay(os.path.join(replays, 'New run.btreplay'))
        print('added a third replay, waiting 5s ...')
        time.sleep(5)
        print('after real change  :', ev(ws, CHECK, id_=14))
        print('cards now          :', ev(ws, "document.querySelectorAll('.media__card').length", id_=15))

        # the picker: open it, wait across a tick, see whether the element survived
        ev(ws, "document.querySelectorAll('*').forEach(n=>n.style.transition='none'); 'ok'")
        opened = ev(ws, """(() => {
          const s = document.querySelector('.media__card select');
          if (!s) return 'no select';
          s.focus();
          s.showPicker ? s.showPicker() : null;
          return document.querySelector('select:open') ? 'open' : 'focus-only';
        })()""", id_=16)
        print('picker             :', opened)
        time.sleep(5)
        print('select survived    :', ev(ws, "document.querySelectorAll('.media__card select').length", id_=17))
        print('still :open        :', ev(ws, "(() => { try { return !!document.querySelector('select:open'); } catch (e) { return 'unsupported'; } })()", id_=18))

        data_png = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=19)
        with open(os.path.join(OUT, 'poll.png'), 'wb') as fh:
            fh.write(base64.b64decode(data_png['result']['data']))
        ws.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except Exception:
            proc.kill()


if __name__ == '__main__':
    main()
