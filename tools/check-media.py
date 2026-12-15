"""Look at a replay tile after the micro-button change.

Two fabricated `.btreplay` files are enough: the tile renders from the zip's `metadata.properties`,
and what this checks is the row of actions at the bottom of it - height, radius, fill, shadow, and
whether exactly one of them is filled with the invert colour.
"""
import base64
import io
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
PORT = 9501
PROFILE = r'C:\tmp\bt-media'
OUT = r'C:\tmp\bt-media-shots'

READ = """(() => {
  const cs = getComputedStyle;
  const cards = document.querySelectorAll('.media__card');
  const first = cards[0];
  const buttons = first ? Array.from(first.querySelectorAll('button')) : [];
  const read = (b) => {
    const s = cs(b);
    return {
      text: (b.textContent || '').trim().slice(0, 14),
      h: Math.round(b.getBoundingClientRect().height),
      radius: s.borderRadius,
      bg: s.backgroundColor,
      color: s.color,
      shadow: s.boxShadow === 'none' ? 'none' : s.boxShadow.slice(0, 24)
    };
  };
  return JSON.stringify({
    theme: document.documentElement.dataset.theme,
    cards: cards.length,
    buttons: buttons.map(read),
    primary: document.querySelector('.media__primary') ? read(document.querySelector('.media__primary')) : null,
    empty: !!document.querySelector('.media__foot')
  });
})()"""


def write_replay(path):
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('metadata.properties',
                   'status=SUCCESS\ntime=6.62\njumps=7\nserver=Hypixel: Bridge\n'
                   'created=1765400000000\nprotected=false\nformat=1\n')
        z.writestr('recording.btr', bytes(range(64)))


def prepare():
    data = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data')
    replays = os.path.join(data, 'replays')
    os.makedirs(replays, exist_ok=True)
    write_replay(os.path.join(replays, 'Best run 6.62.btreplay'))
    write_replay(os.path.join(replays, 'Run 2.btreplay'))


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
    prepare()
    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'light'}, fh)
    # i18n sits beside the exe, not inside it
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
        for theme in ('light', 'dark'):
            ev(ws, "document.documentElement.dataset.theme=%r; document.querySelectorAll('*').forEach(n=>n.style.transition='none'); 'ok'" % theme)
            ev(ws, "document.querySelector('.segmented__item[data-view=\"replays\"]').click(); 'ok'", id_=11)
            time.sleep(1.2)
            print('---', theme, '---')
            print(ev(ws, READ, id_=12))
            data = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=13)
            with open(os.path.join(OUT, theme + '.png'), 'wb') as fh:
                fh.write(base64.b64decode(data['result']['data']))
        ws.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except Exception:
            proc.kill()


if __name__ == '__main__':
    main()
