"""Every label-and-control row lights up under the pointer, and nothing moves when it does.

Checks the computed style rather than a screenshot: `::before` opacity goes 0 → 1 on the rows that
carry their own highlight, `background-color` changes on the onboarding rows, and the row's box is
identical before and after — the request was explicit that only the paint may change.

Run: python branches/replays-2.4.0-test.1/tools/check-row-hover.py
"""
import json
import os
import shutil
import socket
import subprocess
import sys
import time
import urllib.request

import websocket

ROOT = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1'
WORK = r'C:\tmp\bt-workbench-run'
EXE = os.environ.get('BT_TEST_EXE') or os.path.join(WORK, 'Xelun.exe')
PORT = int(os.environ.get('BT_TEST_PORT', '9581'))
PROFILE = r'C:\tmp\bt-hover-profile'
SHOTS = r'C:\tmp\bt-hover-shots'

PROBE = """(() => {
  const row = document.querySelector('%s');
  if (!row) return null;
  const rect = row.getBoundingClientRect();
  const before = getComputedStyle(row, '::before');
  const self = getComputedStyle(row);
  return JSON.stringify({
    rect: { x: Math.round(rect.left), y: Math.round(rect.top),
            w: Math.round(rect.width), h: Math.round(rect.height) },
    beforeOpacity: before.opacity,
    beforeBackground: before.backgroundColor,
    selfBackground: self.backgroundColor,
    transition: before.transitionProperty + ' ' + before.transitionDuration
  });
})()"""


def cdp(ws, method, params=None, id_=1):
    ws.send(json.dumps({'id': id_, 'method': method, 'params': params or {}}))
    while True:
        msg = json.loads(ws.recv())
        if msg.get('id') == id_:
            return msg


def ev(ws, expr, id_=10):
    out = cdp(ws, 'Runtime.evaluate',
              {'expression': expr, 'returnByValue': True, 'awaitPromise': True}, id_=id_)
    result = out.get('result', {})
    if 'exceptionDetails' in result:
        raise SystemExit('page threw: %s' % json.dumps(result['exceptionDetails'])[:400])
    return result['result'].get('value')


def probe(ws, selector):
    raw = ev(ws, PROBE % selector, id_=12)
    return json.loads(raw) if isinstance(raw, str) else None


def move(ws, x, y, id_=60):
    cdp(ws, 'Input.dispatchMouseEvent',
        {'type': 'mouseMoved', 'x': float(x), 'y': float(y), 'button': 'none'}, id_=id_)


def launch():
    env = dict(os.environ)
    env['APPDATA'] = os.path.join(PROFILE, 'roaming')
    env['LOCALAPPDATA'] = os.path.join(PROFILE, 'localappdata')
    env['XELUN_DEBUG_PORT'] = str(PORT)
    proc = subprocess.Popen([EXE], cwd=WORK, env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    ws_url = None
    for _ in range(60):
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
    ws = websocket.create_connection(ws_url, timeout=60)
    cdp(ws, 'Page.enable', id_=1)
    time.sleep(1.8)
    cdp(ws, 'Emulation.setDeviceMetricsOverride',
        {'width': 1180, 'height': 820, 'deviceScaleFactor': 1, 'mobile': False}, id_=2)
    return proc, ws


def close(proc, ws):
    try:
        ws.close()
    except Exception:
        pass
    proc.terminate()
    try:
        proc.wait(timeout=8)
    except subprocess.TimeoutExpired:
        proc.kill()
    time.sleep(0.8)


def shot(ws, name, id_=70):
    data = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=id_)
    with open(os.path.join(SHOTS, name), 'wb') as fh:
        fh.write(__import__('base64').b64decode(data['result']['data']))


def main():
    with socket.socket() as probe_socket:
        if probe_socket.connect_ex(('127.0.0.1', PORT)) == 0:
            raise SystemExit('port %d is already in use' % PORT)
    shutil.rmtree(os.path.join(PROFILE, 'localappdata', 'Xelun'), ignore_errors=True)
    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark', 'appLanguage': 'zh-CN'}, fh)
    os.makedirs(SHOTS, exist_ok=True)

    problems = []
    proc, ws = launch()
    try:
        # ---- settings page: .srow ----
        ev(ws, "document.querySelector('.segmented__item[data-view=\"settings\"]').click(); 'ok'", id_=20)
        time.sleep(0.6)
        move(ws, 5, 5, id_=21)
        time.sleep(0.4)
        rest = probe(ws, '.srow')
        if not rest:
            raise SystemExit('no .srow on the settings page')
        print('rest: opacity=%s rect=%s' % (rest['beforeOpacity'], rest['rect']))
        cx = rest['rect']['x'] + rest['rect']['w'] / 2
        cy = rest['rect']['y'] + rest['rect']['h'] / 2
        move(ws, cx, cy, id_=22)
        # Wait for the fade to finish rather than for a fixed slice of wall clock: the first
        # `mouseMoved` can sit in the webview's queue until the next composited frame, so a fixed
        # sleep sometimes samples the transition at 7 % and calls it a failure.
        # 等淡入走完，而不是等一段固定的墙钟时间：第一个 `mouseMoved` 可能躺在 webview 的队列里等到
        # 下一个合成帧，所以固定 sleep 有时会在过渡走到 7% 时取样，然后把它当成失败。
        deadline = time.time() + 4.0
        hover = probe(ws, '.srow')
        while time.time() < deadline and float(hover['beforeOpacity']) < 0.99:
            time.sleep(0.2)
            hover = probe(ws, '.srow')
        print('hover: opacity=%s background=%s rect=%s'
              % (hover['beforeOpacity'], hover['beforeBackground'], hover['rect']))
        shot(ws, 'settings-hover.png', id_=23)
        if float(hover['beforeOpacity']) < 0.99:
            problems.append('.srow did not light up on hover (opacity %s)' % hover['beforeOpacity'])
        # The colour is constant and the opacity is what animates, so the thing to check is that the
        # pseudo-element has a colour at all — a fully transparent one would fade in to nothing.
        # 颜色是常量、动的是 opacity，所以要查的是伪元素有没有颜色——完全透明的话，淡入也是淡入一个空。
        if hover['beforeBackground'] in ('rgba(0, 0, 0, 0)', 'transparent'):
            problems.append('.srow highlight has no colour (%s)' % hover['beforeBackground'])
        if hover['rect'] != rest['rect']:
            problems.append('.srow changed box on hover: %s -> %s' % (rest['rect'], hover['rect']))
        if '0.22s' not in hover['transition'] and '220ms' not in hover['transition']:
            problems.append('.srow highlight transition is %r' % hover['transition'])

        # leave the row: the highlight must fade back
        move(ws, 5, 5, id_=24)
        deadline = time.time() + 4.0
        after = probe(ws, '.srow')
        while time.time() < deadline and float(after['beforeOpacity']) > 0.01:
            time.sleep(0.2)
            after = probe(ws, '.srow')
        print('after: opacity=%s' % after['beforeOpacity'])
        if float(after['beforeOpacity']) > 0.01:
            problems.append('.srow stayed lit after the pointer left (opacity %s)' % after['beforeOpacity'])

        # ---- plugin page: .prow ----
        ev(ws, "document.querySelector('.segmented__item[data-view=\"plugins\"]').click(); 'ok'", id_=30)
        time.sleep(0.8)
        prow = probe(ws, '.prow')
        if prow:
            move(ws, prow['rect']['x'] + 60, prow['rect']['y'] + prow['rect']['h'] / 2, id_=31)
            deadline = time.time() + 4.0
            prow_hover = probe(ws, '.prow')
            while time.time() < deadline and float(prow_hover['beforeOpacity']) < 0.99:
                time.sleep(0.2)
                prow_hover = probe(ws, '.prow')
            print('prow hover: opacity=%s' % prow_hover['beforeOpacity'])
            if float(prow_hover['beforeOpacity']) < 0.99:
                problems.append('.prow did not light up on hover (opacity %s)' % prow_hover['beforeOpacity'])
        else:
            print('prow: none on this page (skipped)')

        # ---- onboarding sheet: .obset__row ----
        has_obset = ev(ws, "!!document.querySelector('.obset__row')", id_=40)
        if has_obset:
            ob = probe(ws, '.obset__row')
            move(ws, ob['rect']['x'] + 40, ob['rect']['y'] + ob['rect']['h'] / 2, id_=41)
            time.sleep(0.45)
            ob_hover = probe(ws, '.obset__row')
            print('obset hover: background=%s' % ob_hover['selfBackground'])
            if ob_hover['selfBackground'] == ob['selfBackground']:
                problems.append('.obset__row did not change background on hover')
        else:
            print('obset: not on screen (its rule is checked from the stylesheet, see below)')

        # The onboarding rule lives in CSS the settings page never mounts, so read the rule itself.
        rule = ev(ws, """(() => {
          for (const sheet of document.styleSheets) {
            let rules;
            try { rules = sheet.cssRules; } catch (e) { continue; }
            for (const rule of rules) {
              if (rule.selectorText && rule.selectorText.indexOf('.obset__row:not(.is-disabled):hover') >= 0) {
                return rule.style.background + '|' + rule.style.transition;
              }
            }
          }
          return '';
        })()""", id_=42)
        print('obset rule: %r' % rule)
        if not rule:
            problems.append('no .obset__row hover rule in the stylesheet')
    finally:
        close(proc, ws)

    print()
    if problems:
        for problem in problems:
            print('FAILED  ' + problem)
        sys.exit(1)
    print('OK: rows highlight on hover with a 220ms fade, boxes unchanged, and it fades back out')


if __name__ == '__main__':
    main()
