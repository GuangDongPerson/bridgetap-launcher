r"""The log segment: off by default, switched from the launcher's own settings, animated both ways.

What this checks:

  1. A fresh install shows the segment folded away before the first paint, and the page was opened
     without the `?log=1` hint.
  2. The switch is on the launcher's settings page — and *not* on BridgeTap's page any more, which is
     the whole point of where it lives: the bar belongs to this window, so the switch that fills it
     sits with this window's other choices.
  3. Flipping it on brings the segment back *over a transition* — sampled frame by frame, because a
     segment that appears in one frame is a segment the eye reads as a glitch, and the settled state
     looks identical either way.
  4. The value is persisted in `settings.json` (the launcher's file, not the plugin's properties),
     and the next launch paints the segment immediately — the host reads the switch while building
     the URL, hence `?log=1` — with the row itself already showing as on.
  5. Flipping it off folds it away again, is persisted, and the launch after that is back to folded.

Run: python branches/replays-2.4.0-test.1/tools/check-log-tab.py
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
PORT = int(os.environ.get('BT_TEST_PORT', '9541'))
PROFILE = r'C:\tmp\bt-logtab-profile'
SHOTS = r'C:\tmp\bt-logtab-shots'

SEGMENT = """(() => {
  const item = document.querySelector('.segmented__item[data-view="log"]');
  if (!item) return null;
  const style = getComputedStyle(item);
  return JSON.stringify({
    hidden: item.hidden,
    width: Math.round(item.getBoundingClientRect().width * 10) / 10,
    opacity: style.opacity,
    display: style.display,
    search: location.search,
    count: document.querySelectorAll('.segmented__item').length
  });
})()"""

FADE = """(async () => {
  const frames = [];
  const t0 = performance.now();
  await new Promise((done) => {
    function step() {
      const item = document.querySelector('.segmented__item[data-view="log"]');
      frames.push([
        Math.round(performance.now() - t0),
        item ? Math.round(item.getBoundingClientRect().width * 10) / 10 : -1,
        item ? Number(getComputedStyle(item).opacity) : -1
      ]);
      if (performance.now() - t0 < 420) requestAnimationFrame(step);
      else done();
    }
    requestAnimationFrame(step);
  });
  return JSON.stringify(frames);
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


def segment(ws):
    raw = ev(ws, SEGMENT)
    return json.loads(raw) if isinstance(raw, str) else raw


def settings_file():
    return os.path.join(PROFILE, 'roaming', 'Xelun', 'settings.json')


def persisted():
    """The switch as it sits on disk, or None when the key is absent.

    Read from the launcher's own file: a value here that the plugin's properties file also carried
    would be the old arrangement, and the point of this test is that it moved.
    """
    try:
        with open(settings_file(), encoding='utf-8') as fh:
            return json.load(fh).get('showLogTab')
    except FileNotFoundError:
        return None


def bridge_tap_config():
    """BridgeTap's properties file — the one the switch used to be written into."""
    return os.path.join(PROFILE, 'roaming', '.minecraft', 'config', 'bridgetap.properties')


def bridge_tap_has_switch():
    try:
        with open(bridge_tap_config(), encoding='utf-8') as fh:
            return any(line.strip().startswith('showLogTab=') for line in fh)
    except FileNotFoundError:
        return False


def launch(profile=PROFILE):
    env = dict(os.environ)
    env['APPDATA'] = os.path.join(profile, 'roaming')
    env['LOCALAPPDATA'] = os.path.join(profile, 'localappdata')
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
    time.sleep(1.6)
    cdp(ws, 'Emulation.setDeviceMetricsOverride',
        {'width': 1080, 'height': 760, 'deviceScaleFactor': 1, 'mobile': False}, id_=2)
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


def open_settings(ws):
    ev(ws, "document.querySelector('.segmented__item[data-view=\"settings\"]').click(); 'ok'", id_=20)
    time.sleep(0.9)
    found = ev(ws, "!!document.querySelector('.srow[data-key=\"showLogTab\"] .switch')", id_=21)
    if not found:
        raise SystemExit("the launcher settings page has no showLogTab row")


def switch_state(ws):
    return ev(ws, "(() => { const s = document.querySelector('.srow[data-key=\"showLogTab\"] .switch');"
                  "return s ? s.getAttribute('aria-checked') : 'no row'; })()", id_=22)


def flip(ws):
    """Click the switch and sample the segment while it moves."""
    ev(ws, "document.querySelector('.srow[data-key=\"showLogTab\"] .switch').click(); 'ok'", id_=30)
    raw = ev(ws, FADE, id_=31)
    frames = json.loads(raw) if isinstance(raw, str) else raw
    time.sleep(0.4)
    return frames


def shot(ws, name, id_):
    png = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=id_)
    with open(os.path.join(SHOTS, name), 'wb') as fh:
        fh.write(base64.b64decode(png['result']['data']))


def check_migration(problems):
    """An install coming from the build that kept this switch in BridgeTap's file.

    The choice is in the properties file and nothing at all is in `settings.json`. A launch has to
    carry it across: the segment appears at first paint, and the settings file records it, so the
    switch does not silently reset once on upgrade.
    """
    profile = PROFILE + '-old'
    shutil.rmtree(profile, ignore_errors=True)
    roaming = os.path.join(profile, 'roaming')
    local = os.path.join(profile, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun'),
              os.path.join(roaming, '.minecraft', 'config')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark', 'appLanguage': 'zh-CN'}, fh)
    old_props = os.path.join(roaming, '.minecraft', 'config', 'bridgetap.properties')
    with open(old_props, 'w', encoding='utf-8') as fh:
        fh.write('#BridgeTap Configuration\nshowLogTab=true\nlanguage=auto\n')

    print('--- 0. upgrade from the build that kept the switch in BridgeTap\'s file ---')
    proc, ws = launch(profile)
    try:
        start = segment(ws)
        print('  segment:', start)
        if start['hidden'] or 'log=1' not in start['search']:
            problems.append('the old switch was not carried across: %s' % start)
        with open(os.path.join(roaming, 'Xelun', 'settings.json'), encoding='utf-8') as fh:
            saved = json.load(fh).get('showLogTab')
        print('  settings.json now says:', saved)
        if saved is not True:
            problems.append('the migrated value did not reach settings.json: %r' % saved)
    finally:
        close(proc, ws)
        shutil.rmtree(profile, ignore_errors=True)


def main():
    with socket.socket() as probe:
        if probe.connect_ex(('127.0.0.1', PORT)) == 0:
            raise SystemExit('port %d is already in use' % PORT)
    shutil.rmtree(PROFILE, ignore_errors=True)
    os.makedirs(SHOTS, exist_ok=True)
    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun'),
              os.path.join(roaming, '.minecraft', 'config')):
        os.makedirs(d, exist_ok=True)
    # No `showLogTab` in the file, so this is also the "absent reads as off" case.
    # 文件里没有 `showLogTab`，所以这同时也是"缺省读成关"的那个情况。
    with open(settings_file(), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark', 'appLanguage': 'zh-CN'}, fh)
    with open(bridge_tap_config(), 'w', encoding='utf-8') as fh:
        fh.write('#BridgeTap Configuration\n')

    problems = []
    check_migration(problems)

    print('--- 1. first launch: the segment is folded away ---')
    proc, ws = launch()
    try:
        start = segment(ws)
        print('  segment:', start)
        if not start['hidden']:
            problems.append('the log segment was visible on a fresh profile')
        if 'log=1' in start['search']:
            problems.append('the page was opened with the hint on, for a switch that is off')
        if start['count'] != 7:
            problems.append('the bar does not hold seven items in the markup: %d' % start['count'])
        shot(ws, 'folded.png', 40)

        print('--- 2. where the switch lives ---')
        open_settings(ws)
        print('  settings page, row state:', switch_state(ws))
        shot(ws, 'settings-off.png', 41)
        ev(ws, "document.querySelector('.segmented__item[data-view=\"plugins\"]').click(); 'ok'", id_=42)
        time.sleep(0.6)
        ev(ws, "document.querySelector('.pcard[data-id=\"bridgetap\"]').click(); 'ok'", id_=43)
        time.sleep(1.0)
        # Scoped to the visible view: every page's markup stays in the DOM after it is drawn, so a
        # bare `querySelector` here finds the row on the *settings* page and reports it as a stray.
        # 按可见视图收窄：各页画完之后都留在 DOM 里，裸 `querySelector` 会命中**设置页**那一行，把它
        # 报成"还在插件页"。
        stray = ev(ws, "(() => { const view = document.querySelector('.view.is-active');"
                       "return !!(view && view.querySelector('.srow[data-key=\"showLogTab\"]')); })()", id_=44)
        print('  BridgeTap page still has the row:', stray)
        if stray:
            problems.append('the switch is still drawn on the BridgeTap page')
        shot(ws, 'bridgetap.png', 45)

        print('--- 3. switch it on from the launcher settings page ---')
        open_settings(ws)
        frames = flip(ws)
        growing = [f for f in frames if 0.5 < f[1] < 60]
        after = segment(ws)
        print('  frames: %d (%d mid-reveal), last width %s' % (len(frames), len(growing), frames[-1][1]))
        print('  segment now:', after)
        if not growing:
            problems.append('the segment appeared in one frame, not over a transition')
        if after['hidden'] or after['width'] < 10:
            problems.append('the segment did not end up visible: %s' % after)
        if 'log=1' not in after['search']:
            problems.append('the URL hint was not updated: %s' % after['search'])
        if persisted() is not True:
            problems.append('settings.json did not record the switch: %r' % persisted())
        if bridge_tap_has_switch():
            problems.append("BridgeTap's properties file was written to as well")
        shot(ws, 'settings-on.png', 46)
    finally:
        close(proc, ws)

    print('--- 4. relaunch: visible from the first paint ---')
    proc, ws = launch()
    try:
        start = segment(ws)
        print('  segment:', start)
        if start['hidden'] or start['width'] < 10:
            problems.append('the segment was not painted on at launch: %s' % start)
        if 'log=1' not in start['search']:
            problems.append('the host did not pass the hint: %s' % start['search'])
        open_settings(ws)
        row = switch_state(ws)
        print('  settings page, row state:', row)
        if row != 'true':
            problems.append('the row did not come up on after a launch: %r' % row)

        print('--- 5. switch it off again ---')
        frames = flip(ws)
        shrinking = [f for f in frames if 0.5 < f[1] < 60]
        after = segment(ws)
        print('  frames: %d (%d mid-fold), last width %s' % (len(frames), len(shrinking), frames[-1][1]))
        print('  segment now:', after)
        if not shrinking:
            problems.append('the segment vanished in one frame, not over a transition')
        if not after['hidden']:
            problems.append('the segment did not end up hidden: %s' % after)
        if 'log=1' in after['search']:
            problems.append('the URL hint was not cleared: %s' % after['search'])
        if persisted() is not False:
            problems.append('settings.json did not record the switch off: %r' % persisted())
    finally:
        close(proc, ws)

    print('--- 6. relaunch again: folded from the first paint ---')
    proc, ws = launch()
    try:
        start = segment(ws)
        print('  segment:', start)
        if not start['hidden']:
            problems.append('the segment came back after it was switched off: %s' % start)
        if 'log=1' in start['search']:
            problems.append('a stale hint survived the switch: %s' % start['search'])
        open_settings(ws)
        row = switch_state(ws)
        print('  settings page, row state:', row)
        if row != 'false':
            problems.append('the row did not come up off after a launch: %r' % row)
        shot(ws, 'folded-again.png', 47)
    finally:
        close(proc, ws)

    print()
    if problems:
        for problem in problems:
            print('FAILED  ' + problem)
        sys.exit(1)
    print('OK: off by default, switched from launcher settings, animated both ways, stored there')


if __name__ == '__main__':
    main()
