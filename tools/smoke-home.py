"""Read the workbench surfaces in both themes over CDP.

A screenshot only says "darker" or "lighter"; the computed values say whether the groove is one
step below the canvas and whether the pill is one step above the groove, which is the whole design.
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
SRC = os.path.join(ROOT, r'Xelun-Launcher-Rust\dist\Xelun-Launcher-2.4.0-test.18')
BUILT = os.path.join(ROOT, r'Xelun-Launcher-Rust\target\release\xelun-launcher.exe')
WORK = r'C:\tmp\bt-workbench-run'
EXE = os.path.join(WORK, 'Xelun.exe')
PORT = 9461
PROFILE = r'C:\tmp\bt-workbench'
OUT = r'C:\tmp\bt-workbench-shots'

READ = """(() => {
  const cs = getComputedStyle;
  const box = (sel) => {
    const n = document.querySelector(sel);
    if (!n) return null;
    const s = cs(n);
    return {
      bg: s.backgroundColor,
      img: s.backgroundImage === 'none' ? 'none' : s.backgroundImage.slice(0, 48),
      border: s.borderTopColor + ' / ' + s.borderTopWidth,
      shadow: s.boxShadow === 'none' ? 'none' : s.boxShadow.slice(0, 130),
      blur: s.backdropFilter === 'none' ? 'none' : s.backdropFilter,
      color: s.color
    };
  };
  const root = cs(document.documentElement);
  const token = (name) => root.getPropertyValue(name).trim();
  const btn = document.querySelector('.btn--primary');
  const wasDisabled = btn ? btn.disabled : null;
  let idle = null, ready = null;
  if (btn) {
    /* Transitions have to be off while sampling: `.btn` animates background-color over 220 ms, so a
     * reading taken immediately after flipping `disabled` returns the colour it is leaving, not the
     * one it is going to. */
    /* 取样期间必须关掉过渡：`.btn` 的 background-color 有 220ms 动画，翻完 disabled 马上读，得到的是
     * 它正在离开的颜色，而不是它要去的颜色。 */
    const saved = btn.style.transition;
    btn.style.transition = 'none';
    btn.disabled = true;
    void btn.offsetWidth;
    idle = box('.btn--primary');
    btn.disabled = false;
    void btn.offsetWidth;
    ready = box('.btn--primary');
    btn.disabled = wasDisabled;
    btn.style.transition = saved;
  }
  const ring = document.querySelector('.empty__ring');
  const ringSlow = document.querySelector('.empty__ring--slow');
  return {
    theme: document.documentElement.dataset.theme || '(unset)',
    tokens: {
      canvas: token('--bg-canvas'),
      groove: token('--bg-segmented'),
      surface: token('--glass-surface'),
      pill: token('--glass-active-pill'),
      blur: token('--glass-blur'),
      accentBg: token('--accent-bg'),
      accentFg: token('--accent-fg')
    },
    html: box('html'),
    shell: box('.shell'),
    grooveEl: box('.segmented'),
    pillEl: box('.segmented__track'),
    guide: box('.guide__item'),
    rescan: box('.ghost'),
    launchIdle: idle,
    launchReady: ready,
    btnDiag: (() => {
      const n = document.querySelector('.btn--primary');
      if (!n) return null;
      const s = cs(n);
      return {
        disabled: n.disabled,
        matchesDisabled: n.matches(':disabled'),
        hasAttr: n.hasAttribute('disabled'),
        btnBg: s.getPropertyValue('--btn-bg').trim(),
        accentBg: s.getPropertyValue('--accent-bg').trim(),
        bgColor: s.backgroundColor,
        bgImage: s.backgroundImage === 'none' ? 'none' : s.backgroundImage.slice(0, 40),
        classes: n.className,
        parentPhase: (document.body.getAttribute('data-phase') || '(none)')
      };
    })(),
    rings: {
      count: document.querySelectorAll('.empty__ring').length,
      anim: ring ? cs(ring).animationName + ' ' + cs(ring).animationDuration : null,
      slowDelay: ringSlow ? cs(ringSlow).animationDelay : null
    },
    scrollbar: token('--scrollbar-thumb'),
    leftovers: {
      grid: !!document.querySelector('.stage__grid'),
      glow: !!document.querySelector('.stage__glow'),
      stageChildren: document.querySelector('.stage') ? document.querySelector('.stage').children.length : -1
    },
    segTrackLeft: (() => {
      const tr = document.querySelector('.segmented__track');
      const it = document.querySelector('.segmented__item.is-active');
      if (!tr || !it) return null;
      return {
        trackLeft: Math.round(tr.getBoundingClientRect().left),
        itemLeft: Math.round(it.getBoundingClientRect().left),
        trackWidth: Math.round(tr.getBoundingClientRect().width),
        itemWidth: Math.round(it.getBoundingClientRect().width),
        trackH: Math.round(tr.getBoundingClientRect().height),
        inlineWidth: tr.style.width || '(none)',
        computedWidth: cs(tr).width,
        inlineTransform: tr.style.transform || '(none)'
      };
    })()
  };
})()"""


def cdp(ws, method, params=None, id_=1):
    ws.send(json.dumps({'id': id_, 'method': method, 'params': params or {}}))
    while True:
        msg = json.loads(ws.recv())
        if msg.get('id') == id_:
            return msg


def main():
    if not os.path.isdir(SRC):
        raise SystemExit('missing dist skeleton: ' + SRC)
    shutil.rmtree(WORK, ignore_errors=True)
    shutil.copytree(SRC, WORK)
    shutil.copy2(BUILT, EXE)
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
        time.sleep(1.2)
        for theme in ('light', 'dark'):
            cdp(ws, 'Runtime.evaluate',
                {'expression': "document.documentElement.dataset.theme=%r;" % theme}, id_=2)
            time.sleep(0.6)
            out = cdp(ws, 'Runtime.evaluate',
                      {'expression': READ, 'returnByValue': True}, id_=3)
            value = out['result']['result'].get('value')
            print('=' * 20, theme, '=' * 20)
            print(json.dumps(value, ensure_ascii=False, indent=2))
            # The button samples ran with transitions off and then restored them; give the 220 ms
            # crossfade time to land before the screenshot, or the shutter catches the frame it is leaving.
            time.sleep(0.5)
            shot = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=4)
            with open(os.path.join(OUT, theme + '.png'), 'wb') as fh:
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
