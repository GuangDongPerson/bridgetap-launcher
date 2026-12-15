"""Shoot every page in both themes, with the launch button forced into its ready state.

The home page with no client running only ever shows the disabled button, so the inverted state - the
one the design cares most about - would never be seen in a screenshot. This flips it by hand, freezes
transitions, and captures the three pages that share the palette.

It also reports the contrast of each text tier against the surface behind it, because the dark
palette's `--text-muted` (#565654) is a deliberately quiet value and the brief asks for the secondary
text to stay readable on glass.
"""
import base64
import json
import os
import subprocess
import time
import urllib.request

import websocket

ROOT = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1'
WORK = r'C:\tmp\bt-workbench-run'
EXE = os.path.join(WORK, 'Xelun.exe')
PORT = 9481
PROFILE = r'C:\tmp\bt-tour'
OUT = r'C:\tmp\bt-tour-shots'

PAGES = [
    ('devices', None),
    ('plugins', 'plugins'),
    ('settings', 'settings'),
]

PREP = """(() => {
  const root = document.documentElement;
  root.dataset.theme = %(theme)r;
  document.querySelectorAll('*').forEach(n => { n.style.transition = 'none'; });
  const btn = document.querySelector('.btn--primary');
  if (btn) { btn.disabled = false; }
  const go = %(view)r;
  if (go) {
    const tab = document.querySelector('.segmented__item[data-view="' + go + '"]');
    if (tab) tab.click();
  } else {
    const tab = document.querySelector('.segmented__item[data-view="devices"]');
    if (tab) tab.click();
  }
  return 'ok';
})()"""

MEASURE = """(() => {
  const cs = getComputedStyle;
  const rgb = (s) => {
    const m = s.match(/[\\d.]+/g);
    return m ? m.slice(0, 3).map(Number) : null;
  };
  const lin = (c) => { c /= 255; return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); };
  const lum = (a) => 0.2126 * lin(a[0]) + 0.7152 * lin(a[1]) + 0.0722 * lin(a[2]);
  const ratio = (fg, bg) => {
    const a = lum(fg), b = lum(bg);
    return ((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)).toFixed(2);
  };
  const shell = rgb(cs(document.querySelector('.shell')).backgroundColor);
  const card = document.querySelector('.card, .pcard, .scard, .guide__item, .panel');
  const cardBg = card ? rgb(cs(card).backgroundColor) : shell;
  const ink = rgb(cs(document.body).color);
  const ink2El = document.querySelector('.counter, .subhead, .tip');
  const ink3El = document.querySelector('.tip, .counter');
  return JSON.stringify({
    theme: document.documentElement.dataset.theme,
    shell: shell,
    card: cardBg,
    textPrimary: ink,
    contrastPrimary: ratio(ink, cardBg),
    contrastPrimaryOnShell: ratio(ink, shell),
    mutedSample: ink3El ? cs(ink3El).color : null,
    contrastMuted: ink3El ? ratio(rgb(cs(ink3El).color), shell) : null,
    view: (document.querySelector('.view.is-active') || {}).id || '(none)'
  });
})()"""


def cdp(ws, method, params=None, id_=1):
    ws.send(json.dumps({'id': id_, 'method': method, 'params': params or {}}))
    while True:
        msg = json.loads(ws.recv())
        if msg.get('id') == id_:
            return msg


def main():
    os.makedirs(OUT, exist_ok=True)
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
            for name, view in PAGES:
                cdp(ws, 'Runtime.evaluate',
                    {'expression': PREP % {'theme': theme, 'view': view}}, id_=3)
                time.sleep(0.45)
                out = cdp(ws, 'Runtime.evaluate',
                          {'expression': MEASURE, 'returnByValue': True}, id_=4)
                print('%-6s %-9s %s' % (theme, name, out['result']['result'].get('value')))
                shot = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=5)
                with open(os.path.join(OUT, '%s-%s.png' % (theme, name)), 'wb') as fh:
                    fh.write(base64.b64decode(shot['result']['data']))
        ws.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except Exception:
            proc.kill()


if __name__ == '__main__':
    main()
