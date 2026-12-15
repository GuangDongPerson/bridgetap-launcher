"""Checks that Reveal lands on the file, not on Documents.

The reported failure was: click 显示 on a replay whose name contains spaces, and Explorer opens the
Documents folder instead. A screenshot cannot tell "opened the right folder" from "opened the right
folder and selected nothing", so this asks the shell which item is focused in the window that appeared.

Run: python branches/replays-2.4.0-test.1/tools/check-reveal.py
"""
import json
import os
import shutil
import subprocess
import sys
import time
import urllib.request

import websocket

ROOT = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1'
WORK = r'C:\tmp\bt-workbench-run'
EXE = os.path.join(WORK, 'Xelun.exe')
PORT = 9531
PROFILE = r'C:\tmp\bt-reveal'

FOCUSED = r"""
$shell = New-Object -ComObject Shell.Application
$rows = @()
foreach ($w in $shell.Windows()) {
  try {
    $path = $w.Document.Folder.Self.Path
    $item = $w.Document.FocusedItem
    $sel = $w.Document.SelectedItems()
    $names = @()
    foreach ($s in $sel) { $names += $s.Name }
    $rows += [pscustomobject]@{
      folder = $path
      focused = if ($item) { $item.Name } else { '' }
      selected = ($names -join '|')
    }
  } catch {}
}
$rows | ConvertTo-Json -Compress
"""


def write_replay(path, seconds):
    import zipfile
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('metadata.properties',
                   'status=SUCCESS\ntime=%.2f\njumps=3\nserver=9wmc.xyz\n'
                   'created=1765400000000\nprotected=false\nformat=1\n' % seconds)
        z.writestr('recording.btr', bytes(range(64)))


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


def explorer_windows():
    out = subprocess.run(
        ['powershell', '-NoProfile', '-NonInteractive', '-Command', FOCUSED],
        capture_output=True, text=True, encoding='utf-8', errors='replace')
    text = (out.stdout or '').strip()
    if not text:
        return []
    try:
        data = json.loads(text)
    except json.JSONDecodeError:
        return []
    return data if isinstance(data, list) else [data]


def close_explorer_windows():
    """Closes only the Explorer windows this test opened, by folder path."""
    script = r"""
$shell = New-Object -ComObject Shell.Application
foreach ($w in $shell.Windows()) {
  try {
    if ($w.Document.Folder.Self.Path -like '*Xelun\plugin\bridgetap-replays*') { $w.Quit() }
  } catch {}
}
"""
    subprocess.run(['powershell', '-NoProfile', '-NonInteractive', '-Command', script],
                   capture_output=True)


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    data = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data')
    replays = os.path.join(data, 'replays')
    os.makedirs(replays, exist_ok=True)
    # The name is the point: spaces, and the plugin's own "time + date" pattern.
    spaced = 'Success 17.80s test case.btreplay'
    write_replay(os.path.join(replays, spaced), 17.8)
    write_replay(os.path.join(replays, 'Plain.btreplay'), 1.0)

    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark', 'appLanguage': 'zh-CN'}, fh)

    shutil.rmtree(os.path.join(WORK, 'i18n'), ignore_errors=True)
    shutil.copytree(os.path.join(ROOT, r'Xelun-Launcher-Rust\assets\i18n'),
                    os.path.join(WORK, 'i18n'))

    close_explorer_windows()

    env = dict(os.environ)
    env['APPDATA'] = roaming
    env['LOCALAPPDATA'] = local
    env['XELUN_DEBUG_PORT'] = str(PORT)
    proc = subprocess.Popen([EXE], cwd=WORK, env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    problems = []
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

        ws = websocket.create_connection(ws_url, timeout=40)
        cdp(ws, 'Page.enable', id_=1)
        time.sleep(1.8)
        ev(ws, "document.querySelector('.segmented__item[data-view=\"replays\"]').click(); 'ok'", id_=11)
        time.sleep(1.0)

        cards = json.loads(ev(ws, """(() => {
          const view = document.querySelector('.view.is-active');
          return JSON.stringify(Array.from(view.querySelectorAll('.media__card')).map((c) => c.dataset.file));
        })()""", id_=12) or '[]')
        print('cards:', cards)
        if spaced not in cards:
            problems.append('the spaced name is not on the page: %s' % spaced)

        # ---------------------------------------------------------------- the file that exists
        result = ev(ws, """(async () => {
          return JSON.stringify(await window.bridge.media.reveal('replay', %s));
        })()""" % json.dumps(spaced), id_=13)
        print('reveal(existing) ->', result)
        payload = json.loads(result or '{}')
        if payload.get('ok') is not True:
            problems.append('reveal reported failure for an existing file: %s' % payload)

        time.sleep(1.6)
        windows = explorer_windows()
        print('explorer windows:')
        for row in windows:
            print('   folder=%r focused=%r selected=%r'
                  % (row.get('folder'), row.get('focused'), row.get('selected')))
        # Only a window whose folder is `replays` counts. An earlier run, or the 打开目录 button, can
        # leave a window on `...\data` open, and matching on "the path mentions the plugin" would pick
        # that one up and report the wrong thing.
        # 只有目录名正好是 `replays` 的窗口算数。上一轮测试、或者「打开目录」按钮，都可能在 `...\data`
        # 上留下一个窗口，而"路径里提到插件"这种匹配会把它选中，报出错误结论。
        mine = [w for w in windows
                if os.path.normcase(os.path.basename((w.get('folder') or '').rstrip('\\'))) == 'replays'
                and 'bridgetap-replays' in (w.get('folder') or '')]
        if not mine:
            problems.append('no Explorer window opened on the replays folder')
        else:
            row = mine[-1]
            focused = row.get('focused') or ''
            if focused != spaced:
                problems.append('the spaced file was not selected; folder=%r focused=%r'
                                % (row.get('folder'), focused))

        # ---------------------------------------------------------------- file deleted underneath
        close_explorer_windows()
        os.remove(os.path.join(replays, spaced))
        time.sleep(0.3)
        result = ev(ws, """(async () => {
          return JSON.stringify(await window.bridge.media.reveal('replay', %s));
        })()""" % json.dumps(spaced), id_=14)
        print('reveal(missing)  ->', result)
        payload = json.loads(result or '{}')
        if payload.get('ok') is not False or payload.get('code') != 'missing':
            problems.append('a deleted file was not reported as missing: %s' % payload)
        time.sleep(1.2)
        windows = [w for w in explorer_windows() if 'bridgetap-replays' in (w.get('folder') or '')]
        print('after delete, windows on the folder:', len(windows))
        if not windows:
            problems.append('the folder was not opened for a deleted file - the fallback did nothing')

        ws.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except Exception:
            proc.kill()
        close_explorer_windows()

    print('')
    if problems:
        print('FAILED: %d problem(s)' % len(problems))
        for p in problems:
            print('  ' + p)
        raise SystemExit(1)
    print('OK: reveal selects the spaced file, and a deleted one falls back with a code')


if __name__ == '__main__':
    main()
