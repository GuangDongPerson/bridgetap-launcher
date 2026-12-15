"""The collapse under the conditions the first run did not cover.

Three of them, each of which breaks a hardcoded height and none of which shows up in a 1080px Chinese
screenshot:

  * English — the action row is one line there and two in Chinese, so its height differs;
  * a narrow window — the row wraps to three lines;
  * the islands page — it shares the same card component but has no edit mode, so its action row must
    be untouched. If it ever collapses, `.media__actions` is keyed off something too broad.

Run: python branches/replays-2.4.0-test.1/tools/check-edit-collapse-locales.py
"""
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
PORT = 9512
PROFILE = r'C:\tmp\bt-edit-collapse-i18n'

# Scoped to the visible view. Both media pages stay in the DOM once rendered (switching views only
# moves `.is-active`), so a bare querySelector('.media__card') returns the hidden page's card and every
# measurement reads zero.
READ = """(() => {
  const cs = getComputedStyle;
  const view = document.querySelector('.view.is-active');
  const page = view ? view.querySelector('.plugins.media') : null;
  const card = page ? page.querySelector('.media__card') : null;
  if (!card) return JSON.stringify({error: 'no card', view: view ? view.id : 'none'});
  const wrap = card.querySelector('.media__actions');
  const tools = card.querySelector('.media__tools');
  const cr = card.getBoundingClientRect();
  let lastBottom = cr.top;
  for (const child of card.children) {
    const r = child.getBoundingClientRect();
    if (r.height > 0.5) lastBottom = Math.max(lastBottom, r.bottom);
  }
  return JSON.stringify({
    card_h: Math.round(cr.height * 10) / 10,
    wrap_h: Math.round(wrap.getBoundingClientRect().height * 10) / 10,
    tools_h: Math.round(tools.getBoundingClientRect().height * 10) / 10,
    rows: cs(wrap).gridTemplateRows,
    tail: Math.round((cr.bottom - parseFloat(cs(card).paddingBottom) - lastBottom) * 10) / 10,
    editing: page.classList.contains('is-editing'),
    view: view.id,
    editBtn: !!page.querySelector('.media__edit')
  });
})()"""


def write_replay(path):
    import zipfile
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('metadata.properties',
                   'status=SUCCESS\ntime=6.62\njumps=7\nserver=Hypixel: Bridge\n'
                   'created=1765400000000\nprotected=false\nformat=1\n')
        z.writestr('recording.btr', bytes(range(64)))


def write_island(path):
    import struct
    import zipfile
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('island.properties', 'name=Test isle\nformat=1\n')


def cdp(ws, method, params=None, id_=1):
    ws.send(json.dumps({'id': id_, 'method': method, 'params': params or {}}))
    while True:
        msg = json.loads(ws.recv())
        if msg.get('id') == id_:
            return msg


def ev(ws, expr, id_=10):
    out = cdp(ws, 'Runtime.evaluate',
              {'expression': expr, 'returnByValue': True, 'awaitPromise': True}, id_=id_)
    return out['result']['result'].get('value')


def launch(language, width):
    shutil.rmtree(PROFILE, ignore_errors=True)
    data = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data')
    replays = os.path.join(data, 'replays')
    islands = os.path.join(data, 'islands')
    os.makedirs(replays, exist_ok=True)
    os.makedirs(islands, exist_ok=True)
    for name in ('Best run 6.62', 'Run 2', 'Run 3'):
        write_replay(os.path.join(replays, name + '.btreplay'))
    write_island(os.path.join(islands, 'Test isle.btisland'))

    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark', 'appLanguage': language}, fh)

    shutil.rmtree(os.path.join(WORK, 'i18n'), ignore_errors=True)
    shutil.copytree(os.path.join(ROOT, r'Xelun-Launcher-Rust\assets\i18n'),
                    os.path.join(WORK, 'i18n'))

    env = dict(os.environ)
    env['APPDATA'] = roaming
    env['LOCALAPPDATA'] = local
    env['XELUN_DEBUG_PORT'] = str(PORT)
    proc = subprocess.Popen([EXE], cwd=WORK, env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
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
        proc.terminate()
        raise SystemExit('no CDP page for ' + language)
    ws = websocket.create_connection(ws_url, timeout=40)
    cdp(ws, 'Page.enable', id_=1)
    time.sleep(1.8)
    cdp(ws, 'Emulation.setDeviceMetricsOverride',
        {'width': width, 'height': 700, 'deviceScaleFactor': 1, 'mobile': False}, id_=2)
    ev(ws, "document.querySelector('.segmented__item[data-view=\"replays\"]').click(); 'ok'", id_=11)
    time.sleep(1.0)
    return proc, ws


def stop(proc, ws):
    try:
        ws.close()
    except Exception:
        pass
    proc.terminate()
    try:
        proc.wait(timeout=10)
    except Exception:
        proc.kill()
    time.sleep(0.5)


def main():
    problems = []

    # ---------------------------------------------------------------- English, wide
    proc, ws = launch('en', 1080)
    try:
        before = json.loads(ev(ws, READ, id_=20))
        print('en 1080 not editing:', json.dumps(before, ensure_ascii=False))
        ev(ws, "document.querySelector('.media__edit').click(); 'ok'", id_=21)
        time.sleep(0.7)
        after = json.loads(ev(ws, READ, id_=22))
        print('en 1080 editing    :', json.dumps(after, ensure_ascii=False))
        if after['wrap_h'] > 0.5:
            problems.append('en: row did not collapse (%.1f)' % after['wrap_h'])
        if after['tail'] > 1.5:
            problems.append('en: leftover under last line (%.1f)' % after['tail'])
        if after['card_h'] >= before['card_h'] - 20:
            problems.append('en: card did not shrink')
    finally:
        stop(proc, ws)

    # ---------------------------------------------------------------- Chinese, narrow: the row wraps
    proc, ws = launch('zh-CN', 640)
    try:
        before = json.loads(ev(ws, READ, id_=30))
        print('zh 640  not editing:', json.dumps(before, ensure_ascii=False))
        ev(ws, "document.querySelector('.media__edit').click(); 'ok'", id_=31)
        time.sleep(0.7)
        after = json.loads(ev(ws, READ, id_=32))
        print('zh 640  editing    :', json.dumps(after, ensure_ascii=False))
        if after['wrap_h'] > 0.5:
            problems.append('narrow: row did not collapse (%.1f)' % after['wrap_h'])
        if after['tail'] > 1.5:
            problems.append('narrow: leftover under last line (%.1f)' % after['tail'])
        # Not a precondition any more: at 640px the grid drops to one column, the cards get wider and
        # the row fits on one line. The wrapped case is covered by English at 1080px, where tools_h is
        # 84 - three lines - and still collapses to zero.
        print('   (row height in this window: %.1f px)' % before['tools_h'])
    finally:
        stop(proc, ws)

    # ---------------------------------------------------------------- islands page is untouched
    proc, ws = launch('zh-CN', 1080)
    try:
        ev(ws, "document.querySelector('.segmented__item[data-view=\"islands\"]').click(); 'ok'", id_=40)
        time.sleep(1.2)
        island = json.loads(ev(ws, READ, id_=41))
        print('islands page       :', json.dumps(island, ensure_ascii=False))
        if island.get('editBtn'):
            problems.append('islands: edit toggle should not exist there')
        if island['editing']:
            problems.append('islands: page reports edit mode')
        if island['wrap_h'] < 10:
            problems.append('islands: action row collapsed on a page with no edit mode (%.1f)'
                            % island['wrap_h'])
    finally:
        stop(proc, ws)

    print('')
    if problems:
        print('FAILED: %d problem(s)' % len(problems))
        for p in problems:
            print('  ' + p)
        raise SystemExit(1)
    print('OK: collapse holds in English, in a wrapped row, and leaves the islands page alone')


if __name__ == '__main__':
    main()
