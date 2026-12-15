"""Open a plugin's own page and measure the two-column layout.

Clicks the first tile, reads the grid columns, the card geometry and whether the empty box is there,
then repeats for a plugin that declares no fields (if there is one) and captures both themes.
"""
import base64
import json
import os
import shutil
import subprocess
import time
import urllib.request

import websocket

ROOT = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1'
WORK = r'C:\tmp\bt-workbench-run'
EXE = os.path.join(WORK, 'Xelun.exe')
PORT = 9491
PROFILE = r'C:\tmp\bt-detail'
OUT = r'C:\tmp\bt-detail-shots'

READ = """(() => {
  const cs = getComputedStyle;
  const layout = document.querySelector('.plugin-settings-layout');
  const cards = Array.from(document.querySelectorAll('.settings-section-card'));
  const box = document.querySelector('.settings-empty-box');
  const bar = document.querySelector('.pdetail__bar');
  const btn = document.querySelector('.pdetail__bar .ghost--tiny');
  const layoutStyle = layout ? cs(layout) : null;
  return JSON.stringify({
    theme: document.documentElement.dataset.theme,
    hasLayout: !!layout,
    columns: layoutStyle ? layoutStyle.gridTemplateColumns : null,
    gap: layoutStyle ? layoutStyle.gap : null,
    cardCount: cards.length,
    cardWidths: cards.map(c => Math.round(c.getBoundingClientRect().width)),
    cardBg: cards[0] ? cs(cards[0]).backgroundColor : null,
    cardBlur: cards[0] ? cs(cards[0]).backdropFilter : null,
    cardShadow: cards[0] ? cs(cards[0]).boxShadow.slice(0, 70) : null,
    titles: Array.from(document.querySelectorAll('.settings-section-title')).map(n => n.textContent),
    hasEmptyBox: !!box,
    emptyTitle: box ? box.querySelector('.settings-empty-title').textContent : null,
    emptyDesc: box ? box.querySelector('.settings-empty-desc').textContent : null,
    barButtons: bar ? Array.from(bar.querySelectorAll('button')).map(b => ({
      text: b.textContent.trim(),
      h: Math.round(b.getBoundingClientRect().height),
      radius: cs(b).borderRadius,
      bg: cs(b).backgroundColor,
      shadow: cs(b).boxShadow.slice(0, 20)
    })) : null,
    firstTileBadge: (() => {
      const b = document.querySelector('.pbadge');
      return b ? { radius: cs(b).borderRadius, font: cs(b).fontFamily.split(',')[0], text: b.textContent.trim() } : null;
    })()
  });
})()"""


def cdp(ws, method, params=None, id_=1):
    ws.send(json.dumps({'id': id_, 'method': method, 'params': params or {}}))
    while True:
        msg = json.loads(ws.recv())
        if msg.get('id') == id_:
            return msg


def ev(ws, expr, id_=10):
    out = cdp(ws, 'Runtime.evaluate', {'expression': expr, 'returnByValue': True}, id_=id_)
    return out['result']['result'].get('value')


def shot(ws, name, id_=20):
    data = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=id_)
    with open(os.path.join(OUT, name + '.png'), 'wb') as fh:
        fh.write(base64.b64decode(data['result']['data']))


def main():
    os.makedirs(OUT, exist_ok=True)
    # i18n is an external folder beside the exe, not something embedded in it: replacing only the exe
    # leaves the old strings in place, and every newly added key then renders as its own name.
    # i18n 是 exe 旁边的外部目录，不是内嵌的：只换 exe 会留下旧文案，每个新加的键都会渲染成键名本身。
    shutil.rmtree(os.path.join(WORK, 'i18n'), ignore_errors=True)
    shutil.copytree(os.path.join(ROOT, r'Xelun-Launcher-Rust\assets\i18n'), os.path.join(WORK, 'i18n'))
    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'local')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'light'}, fh)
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
        time.sleep(0.4)

        for theme in ('light', 'dark'):
            ev(ws, "document.documentElement.dataset.theme=%r; document.querySelectorAll('*').forEach(n=>n.style.transition='none'); 'ok'" % theme)
            # go to the plugin grid, then open the first tile
            ev(ws, "document.querySelector('.segmented__item[data-view=\"plugins\"]').click(); 'ok'", id_=11)
            time.sleep(0.6)
            tiles = ev(ws, "JSON.stringify(Array.from(document.querySelectorAll('.pcard')).map(c=>c.dataset.id))", id_=12)
            print('tiles:', tiles)
            ids = json.loads(tiles or '[]')

            for index, pid in enumerate(ids):
                ev(ws, "document.querySelector('.segmented__item[data-view=\"plugins\"]').click(); 'ok'", id_=13)
                time.sleep(0.4)
                ev(ws, "document.querySelectorAll('.pcard')[%d].click(); 'ok'" % index, id_=14)
                time.sleep(0.9)
                print('--- %s / %s ---' % (theme, pid))
                print(ev(ws, READ, id_=15))
                shot(ws, '%s-%s' % (theme, pid), id_=16)
        ws.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except Exception:
            proc.kill()


if __name__ == '__main__':
    main()
