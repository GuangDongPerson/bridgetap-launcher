"""Bulk delete on the replay page: one round trip, and the list matches the folder afterwards.

What this checks:

  1. Deleting a selection goes through exactly one IPC call (`media:delete-many`), not one per file.
     That is the fix: the old code walked the selection with `media:remove`, and each file cost a
     webview round trip — a `postMessage` out and an `evaluate_script` back — which Chromium slows to
     hundreds of milliseconds when the window is not being painted. Forty files were an instant or
     five seconds depending on nothing the user could see.
  2. Every card is gone from the page and every file is gone from the folder.
  3. A file that cannot be deleted stays in both: the row survives and the folder still has it, and
     the toast says how many failed. This is the "no phantom rows, no silent loss" half.

Run: python branches/replays-2.4.0-test.1/tools/check-bulk-delete.py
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
PORT = int(os.environ.get('BT_TEST_PORT', '9571'))
PROFILE = r'C:\tmp\bt-bulkdel-profile'
COUNT = 40

HOOK = """(() => {
  window.__calls = { single: 0, many: 0 };
  const media = window.bridge.media;
  const single = media.remove;
  const many = media.removeMany;
  media.remove = function (...args) { window.__calls.single++; return single.apply(media, args); };
  media.removeMany = function (...args) { window.__calls.many++; return many.apply(media, args); };
  return 'ok';
})()"""

STATE = """(() => {
  const cards = document.querySelectorAll('.view.is-active .media__card');
  const bar = document.querySelector('.mediabar__count');
  const toast = document.querySelector('.toast:not([hidden])');
  return JSON.stringify({
    cards: cards.length,
    count: bar ? bar.textContent : '',
    calls: window.__calls || null,
    toast: toast ? toast.textContent : ''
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


def state(ws):
    return json.loads(ev(ws, STATE, id_=11))


def replay_dir():
    return os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data', 'replays')


def seed(count):
    os.makedirs(replay_dir(), exist_ok=True)
    for index in range(count):
        path = os.path.join(replay_dir(), 'Bulk %03d.btreplay' % index)
        with open(path, 'wb') as fh:
            fh.write(b'PK\x05\x06' + b'\x00' * (900 + index))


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
    ws = websocket.create_connection(ws_url, timeout=90)
    cdp(ws, 'Page.enable', id_=1)
    time.sleep(1.8)
    cdp(ws, 'Emulation.setDeviceMetricsOverride',
        {'width': 1180, 'height': 860, 'deviceScaleFactor': 1, 'mobile': False}, id_=2)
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


def wait_for(ws, predicate, what, timeout=25.0):
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        last = state(ws)
        if predicate(last):
            return last
        time.sleep(0.2)
    raise SystemExit('timed out waiting for %s (last: %s)' % (what, last))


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

    # First launch seeds the built-in plugins; the files go in after that.
    proc, ws = launch()
    close(proc, ws)
    seed(COUNT)

    problems = []
    proc, ws = launch()
    try:
        ev(ws, "document.querySelector('.segmented__item[data-view=\"replays\"]').click(); 'ok'", id_=20)
        first = wait_for(ws, lambda s: s['cards'] >= COUNT, '%d cards' % COUNT)
        print('cards: %d' % first['cards'])

        # --- 1. delete the whole selection ---
        ev(ws, "document.querySelector('.media__edit').click(); 'ok'", id_=21)
        time.sleep(0.4)
        ev(ws, "[...document.querySelectorAll('.view.is-active .media__card')].forEach((c) => c.click()); 'ok'", id_=22)
        picked = wait_for(ws, lambda s: '40' in s['count'], 'the whole selection')
        print('picked: %s' % picked['count'])
        ev(ws, HOOK, id_=23)

        started = time.time()
        ev(ws, "document.querySelector('.mediabar__delete').click(); 'ok'", id_=24)
        time.sleep(0.4)
        ev(ws, "document.getElementById('confirmOk').click(); 'ok'", id_=25)
        after = wait_for(ws, lambda s: s['cards'] == 0, 'the grid to empty')
        elapsed = time.time() - started
        print('delete of %d files: %.2fs, ipc calls=%s' % (COUNT, elapsed, after['calls']))
        left = [n for n in os.listdir(replay_dir()) if n.endswith('.btreplay')] if os.path.isdir(replay_dir()) else []
        print('files left on disk: %d' % len(left))
        if after['calls'] and after['calls']['single']:
            problems.append('%d per-file delete calls were made; the bulk path was not used'
                            % after['calls']['single'])
        if not after['calls'] or after['calls']['many'] != 1:
            problems.append('expected exactly one bulk call, saw %s' % (after['calls'],))
        if left:
            problems.append('%d files are still on disk after deleting the selection' % len(left))

        # --- 2. a file that cannot be deleted stays in the list ---
        # A held handle, not a read-only attribute: on Windows a delete needs FILE_SHARE_DELETE and
        # Python's `open` does not grant it. The read-only attribute would do on a default machine,
        # but this is the failure a player actually hits — the game still has the file open.
        # 用一个拿着的句柄，而不是只读属性：Windows 上删除需要 FILE_SHARE_DELETE，而 Python 的 `open`
        # 不给。只读属性在默认设置的机器上也行，但这个才是玩家真会碰到的失败——游戏还占着文件。
        seed(3)
        held = os.path.join(replay_dir(), 'Bulk 000.btreplay')
        handle = open(held, 'rb')
        ev(ws, "document.querySelector('.media__edit') ? 'ok' : 'ok'", id_=30)
        ev(ws, "location.hash = '#replays'; 'ok'", id_=31)
        time.sleep(0.2)
        # Re-enter the page so the fresh files are listed.
        ev(ws, "document.querySelector('.segmented__item[data-view=\"plugins\"]').click(); 'ok'", id_=32)
        time.sleep(0.2)
        ev(ws, "document.querySelector('.segmented__item[data-view=\"replays\"]').click(); 'ok'", id_=33)
        three = wait_for(ws, lambda s: s['cards'] == 3, 'three cards again')
        ev(ws, "document.querySelector('.media__edit').click(); 'ok'", id_=34)
        time.sleep(0.4)
        ev(ws, "[...document.querySelectorAll('.view.is-active .media__card')].forEach((c) => c.click()); 'ok'", id_=35)
        time.sleep(0.3)
        ev(ws, "document.getElementById('mediaBar') ? 'ok' : 'ok'", id_=36)
        ev(ws, "document.querySelector('.mediabar__delete').click(); 'ok'", id_=37)
        time.sleep(0.4)
        ev(ws, "document.getElementById('confirmOk').click(); 'ok'", id_=38)
        survived = wait_for(ws, lambda s: s['cards'] == 1, 'the undeletable file to stay')
        stuck = [n for n in os.listdir(replay_dir()) if n.endswith('.btreplay')]
        print('after the blocked delete: cards=%d, on disk=%s, toast=%r'
              % (survived['cards'], stuck, survived['toast']))
        if stuck != ['Bulk 000.btreplay']:
            problems.append('the folder does not hold exactly the blocked file: %s' % stuck)
        if '未能删除' not in survived['toast'] and 'could not be deleted' not in survived['toast']:
            problems.append('no failure message was shown for the blocked file: %r' % survived['toast'])
        handle.close()
    finally:
        close(proc, ws)

    print()
    if problems:
        for problem in problems:
            print('FAILED  ' + problem)
        sys.exit(1)
    print('OK: one IPC call per selection, grid and folder agree, blocked file stays with a message')


if __name__ == '__main__':
    main()
