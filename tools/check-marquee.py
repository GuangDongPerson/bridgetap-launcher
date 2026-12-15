"""Marquee selection on the replay grid, driven by real mouse events through CDP.

What this checks:

  1. Outside edit mode the same drag does nothing to the selection — the list may scroll, but no box
     is drawn and no card changes.
  2. In edit mode, a drag that starts in the gap between two rows draws a box, and every card it
     covers is selected, with the floating bar's count following.
  3. Releasing removes the box and keeps the selection.
  4. A press-and-release on a card still toggles that card — the click is not stolen by the box.
  5. A short drag on a card is still a click; only past the longer slop does the box take over.

Run: python branches/replays-2.4.0-test.1/tools/check-marquee.py
"""
import base64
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
PORT = int(os.environ.get('BT_TEST_PORT', '9561'))
PROFILE = r'C:\tmp\bt-marquee-profile'
SHOTS = r'C:\tmp\bt-marquee-shots'

LAYOUT = """(() => {
  const rect = (node) => {
    const r = node.getBoundingClientRect();
    return { left: r.left, top: r.top, right: r.right, bottom: r.bottom, width: r.width, height: r.height };
  };
  const page = document.querySelector('.view.is-active');
  const grid = page && page.querySelector('.media__grid');
  if (!grid) return null;
  const cards = [...grid.querySelectorAll('.media__card')];
  return JSON.stringify({
    grid: rect(grid),
    cards: cards.map((card) => ({ file: card.dataset.file, picked: card.dataset.picked || '0', r: rect(card) })),
    box: !!document.querySelector('.media__marquee'),
    count: (document.querySelector('.mediabar__count') || {}).textContent || '',
    editing: !!document.querySelector('.media.is-editing')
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


def layout(ws):
    raw = ev(ws, LAYOUT, id_=11)
    return json.loads(raw) if isinstance(raw, str) else raw


def mouse(ws, kind, x, y, id_, buttons=None):
    params = {'type': kind, 'x': float(x), 'y': float(y), 'button': 'left', 'clickCount': 1}
    if buttons is not None:
        params['buttons'] = buttons
    cdp(ws, 'Input.dispatchMouseEvent', params, id_=id_)


def drag(ws, start, end, steps=8, pause=0.02):
    """Press at `start`, move to `end` in steps, release. Real events, so the page's own logic runs."""
    mouse(ws, 'mousePressed', start[0], start[1], 40)
    for i in range(1, steps + 1):
        t = i / steps
        mouse(ws, 'mouseMoved', start[0] + (end[0] - start[0]) * t,
              start[1] + (end[1] - start[1]) * t, 41 + i, buttons=1)
        time.sleep(pause)
    mouse(ws, 'mouseReleased', end[0], end[1], 60, buttons=0)


def plugins_root():
    return os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays')


def replay_dir():
    return os.path.join(plugins_root(), 'data', 'replays')


def seed_replays(count=24):
    """Files with recognisable sizes. They are not real archives — the list only needs a name and
    a size to draw a card, and a real .btreplay would take a game to make."""
    os.makedirs(replay_dir(), exist_ok=True)
    for index in range(count):
        path = os.path.join(replay_dir(), 'Run %02d 2026-12-14 00-0%d.btreplay' % (index + 1, index))
        with open(path, 'wb') as fh:
            fh.write(b'PK\x05\x06' + b'\x00' * (900 + index * 120))


def row_gap(cards):
    """A y that is in the blank band between the first and second rows.

    <p>Two cards side by side share a top and a bottom, so averaging a pair gives the card edge, not
    the gap — and a press on that edge depends on which element wins the hit test. Measuring the rows
    instead puts the start where a user would actually press: between two rows.
    """
    tops = sorted({round(card['r']['top']) for card in cards})
    if len(tops) < 2:
        raise SystemExit('only one row of cards: nothing to drag between')
    first = [c for c in cards if round(c['r']['top']) == tops[0]]
    return (max(c['r']['bottom'] for c in first) + tops[1]) / 2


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


def open_replays(ws):
    ev(ws, "document.querySelector('.segmented__item[data-view=\"replays\"]').click(); 'ok'", id_=20)
    time.sleep(1.0)


def main():
    with socket.socket() as probe:
        if probe.connect_ex(('127.0.0.1', PORT)) == 0:
            raise SystemExit('port %d is already in use' % PORT)
    shutil.rmtree(os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin'), ignore_errors=True)
    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark', 'appLanguage': 'zh-CN'}, fh)
    os.makedirs(SHOTS, exist_ok=True)

    problems = []

    # The built-in plugins are seeded on first launch, so the folder has to exist before the files go
    # in. One throwaway launch does that; the real run starts after.
    # 内置插件在第一次启动时才播种，所以文件夹得先存在才能放文件。一次用完即弃的启动把它造出来，
    # 真正的测试在那之后开始。
    proc, ws = launch()
    close(proc, ws)
    seed_replays(24)

    proc, ws = launch()
    try:
        open_replays(ws)
        before = layout(ws)
        if not before or len(before['cards']) < 20:
            raise SystemExit('the replay page has %d cards, wanted 20+'
                             % len((before or {}).get('cards') or []))
        print('cards: %s' % [c['file'][:12] for c in before['cards']])

        # 1. outside edit mode: the same drag must change nothing
        first, second = before['cards'][0], before['cards'][1]
        drag(ws, (first['r']['left'] + 30, row_gap(before['cards'])),
             (second['r']['right'] - 30, second['r']['bottom'] - 10))
        quiet = layout(ws)
        print('non-edit drag: box=%s picked=%s' % (quiet['box'], [c['picked'] for c in quiet['cards']]))
        if quiet['box']:
            problems.append('a box was drawn outside edit mode')
        if any(c['picked'] == '1' for c in quiet['cards']):
            problems.append('a drag outside edit mode changed the selection')

        # 2. edit mode, drag from the gap between rows
        ev(ws, "document.querySelector('.media__edit').click(); 'ok'", id_=30)
        time.sleep(0.5)
        state = layout(ws)
        if not state['editing']:
            raise SystemExit('edit mode did not turn on')
        first, second = state['cards'][0], state['cards'][1]
        start = (first['r']['left'] + 30, row_gap(state['cards']))
        end = (second['r']['right'] - 30, second['r']['bottom'] - 12)
        mouse(ws, 'mousePressed', start[0], start[1], 40)
        for i in range(1, 7):
            t = i / 6
            mouse(ws, 'mouseMoved', start[0] + (end[0] - start[0]) * t,
                  start[1] + (end[1] - start[1]) * t, 41 + i, buttons=1)
            time.sleep(0.03)
        mid = layout(ws)
        print('mid-drag: box=%s picked=%s count=%r'
              % (mid['box'], [c['picked'] for c in mid['cards']], mid['count']))
        shot = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=50)
        with open(os.path.join(SHOTS, 'marquee.png'), 'wb') as fh:
            fh.write(base64.b64decode(shot['result']['data']))
        if not mid['box']:
            problems.append('no selection box was drawn while dragging in edit mode')
        picked_mid = [c for c in mid['cards'] if c['picked'] == '1']
        if not picked_mid:
            problems.append('the box covered cards but none of them was selected')
        if str(len(picked_mid)) not in mid['count']:
            problems.append('the floating bar count is %r for %d picked' % (mid['count'], len(picked_mid)))

        mouse(ws, 'mouseReleased', end[0], end[1], 60, buttons=0)
        time.sleep(0.3)
        after = layout(ws)
        print('after release: box=%s picked=%s count=%r'
              % (after['box'], [c['picked'] for c in after['cards']], after['count']))
        if after['box']:
            problems.append('the box stayed after the release')
        if len([c for c in after['cards'] if c['picked'] == '1']) != len(picked_mid):
            problems.append('the selection changed on release')

        # 3. a plain click on a card still toggles it
        # A card the pointer can actually reach: with 24 cards the last one is below the fold, and a
        # click aimed at a rect outside the window lands on nothing.
        # 一张指针真的够得到的卡片：24 张卡时最后一张在折叠线以下，瞄着窗口外的矩形点击会落空。
        target = next(c for c in after['cards']
                      if c['r']['top'] > 220 and c['r']['bottom'] < 720)
        centre = ((target['r']['left'] + target['r']['right']) / 2,
                  (target['r']['top'] + target['r']['bottom']) / 2)
        before_click = target['picked']
        mouse(ws, 'mousePressed', centre[0], centre[1], 70)
        time.sleep(0.05)
        mouse(ws, 'mouseReleased', centre[0], centre[1], 71, buttons=0)
        time.sleep(0.3)
        clicked = [c for c in layout(ws)['cards'] if c['file'] == target['file']][0]
        print('click on card: %s -> %s' % (before_click, clicked['picked']))
        if clicked['picked'] == before_click:
            problems.append('a click on a card did not toggle it in edit mode')

        # 4. a short drag on a card is still a click; past the longer slop it becomes a box
        state = layout(ws)
        card = state['cards'][0]
        centre = ((card['r']['left'] + card['r']['right']) / 2,
                  (card['r']['top'] + card['r']['bottom']) / 2)
        was = card['picked']
        drag(ws, centre, (centre[0] + 6, centre[1] + 6), steps=4)
        time.sleep(0.25)
        short = [c for c in layout(ws)['cards'] if c['file'] == card['file']][0]
        print('short drag on card: %s -> %s (box drawn? %s)'
              % (was, short['picked'], layout(ws)['box']))
        if short['picked'] == was:
            problems.append('a short drag on a card was swallowed instead of toggling it')

        state = layout(ws)
        card = state['cards'][0]
        centre = ((card['r']['left'] + card['r']['right']) / 2,
                  (card['r']['top'] + card['r']['bottom']) / 2)
        mouse(ws, 'mousePressed', centre[0], centre[1], 80)
        for i in range(1, 5):
            mouse(ws, 'mouseMoved', centre[0] + i * 8, centre[1] + i * 8, 81 + i, buttons=1)
            time.sleep(0.03)
        long_drag = layout(ws)
        mouse(ws, 'mouseReleased', centre[0] + 32, centre[1] + 32, 90, buttons=0)
        print('long drag on card: box drawn? %s' % long_drag['box'])
        if not long_drag['box']:
            problems.append('a long drag that started on a card never became a box')

        # 5. holding the pointer near the bottom edge scrolls the list by itself. The pointer stops
        # moving here on purpose: the frame loop, not a scroll event, is what has to keep it going.
        # 5. 指针停在下方边缘时列表自己滚。这里有意不再移动指针：让它持续滚的必须是那个帧循环，而不是
        # 某个滚动事件。
        state = layout(ws)
        view = ev(ws, "(() => { const v = document.querySelector('.view.is-active');"
                      "const r = v.getBoundingClientRect(); return JSON.stringify({top: r.top, bottom: r.bottom}); })()", id_=95)
        view = json.loads(view)
        ev(ws, "document.querySelector('.view.is-active').scrollTop = 0; 'ok'", id_=96)
        time.sleep(0.2)
        start = (state['grid']['left'] + 60, state['grid']['top'] + 200)
        mouse(ws, 'mousePressed', start[0], start[1], 97)
        for i in range(1, 5):
            mouse(ws, 'mouseMoved', start[0] + i * 10, start[1] + i * 40, 98 + i, buttons=1)
            time.sleep(0.03)
        edge_y = view['bottom'] - 18
        mouse(ws, 'mouseMoved', start[0] + 40, edge_y, 105, buttons=1)
        time.sleep(0.9)
        scrolled = ev(ws, "document.querySelector('.view.is-active').scrollTop", id_=106)
        picked_now = len([c for c in layout(ws)['cards'] if c['picked'] == '1'])
        mouse(ws, 'mouseReleased', start[0] + 40, edge_y, 107, buttons=0)
        print('at the edge: scrollTop=%.0f, picked now %d' % (scrolled or 0, picked_now))
        if not scrolled:
            problems.append('holding at the bottom edge did not scroll the list')
    finally:
        close(proc, ws)

    print()
    if problems:
        for problem in problems:
            print('FAILED  ' + problem)
        sys.exit(1)
    print('OK: box only in edit mode, cards toggle once, click and short drag still click')


if __name__ == '__main__':
    main()
