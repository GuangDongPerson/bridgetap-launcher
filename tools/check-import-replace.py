"""Imports the same plugin twice and looks at the folder.

The claim under test is a filesystem claim, so nothing here reads the UI: it drives
`window.bridge.importPlugin` — the same IPC the confirm button uses — and then counts files.

  1. Import 1.0.0, then 2.0.0: one jar left, and it is the new one.
  2. Then go back to 1.0.0: still one jar. A downgrade is the same event as an upgrade.
  3. A second, unrelated plugin keeps its own jar through all of it.
  4. `enabled: false` survives the replacement (a version bump must not switch a plugin on).
  5. A jar held open by another process: the import refuses, and the folder is byte-for-byte what
     it was — no new jar, no half-written temp.

Run: python branches/replays-2.4.0-test.1/tools/check-import-replace.py
"""
import ctypes
import json
import os
import shutil
import subprocess
import sys
import time
import urllib.request
import zipfile

import websocket

ROOT = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1'
WORK = r'C:\tmp\bt-workbench-run'
EXE = os.environ.get('BT_TEST_EXE') or os.path.join(WORK, 'Xelun.exe')
PORT = 9512
PROFILE = r'C:\tmp\bt-import-profile'
SRC = r'C:\tmp\bt-import-src'

PLUGIN = 'probe-plugin'
OTHER = 'bystander-plugin'


def make_jar(path, plugin_id, version, marker):
    """A minimal but honest plugin: descriptor at the jar root, plus a marker we can identify."""
    descriptor = {
        'id': plugin_id,
        'name': plugin_id,
        'version': version,
        'entry': 'com.example.%s.Agent' % plugin_id.replace('-', '.'),
        'clients': ['lunar'],
        'description': {'en': 'probe', 'zh-CN': '探针'},
    }
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('plugin.json', json.dumps(descriptor))
        z.writestr('marker.txt', marker)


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


def plugin_dir(profile, plugin_id):
    return os.path.join(profile, 'localappdata', 'Xelun', 'plugin', plugin_id)


def jars(profile, plugin_id):
    folder = plugin_dir(profile, plugin_id)
    if not os.path.isdir(folder):
        return []
    return sorted(n for n in os.listdir(folder) if n.lower().endswith('.jar'))


def everything(profile, plugin_id):
    folder = plugin_dir(profile, plugin_id)
    return sorted(os.listdir(folder)) if os.path.isdir(folder) else []


def marker_of(profile, plugin_id):
    folder = plugin_dir(profile, plugin_id)
    names = jars(profile, plugin_id)
    if not names:
        return None
    with zipfile.ZipFile(os.path.join(folder, names[0])) as z:
        return z.read('marker.txt').decode()


def as_dict(value):
    """`returnByValue` hands objects back already decoded; strings still need parsing."""
    return value if isinstance(value, dict) else json.loads(value)


def import_jar(ws, path):
    return as_dict(ev(ws, "window.bridge.importPlugin(%s)" % json.dumps(path)))


def hold_without_share_delete(path):
    """Open `path` so that nobody else may rename or delete it, and hand back the handle.

    Python's own `open()` shares delete permission, which would make the rename succeed — the
    whole point here is a handle that matches what a classloader does.
    """
    FILE_SHARE_READ = 0x1
    OPEN_EXISTING = 3
    GENERIC_READ = 0x80000000
    k32 = ctypes.WinDLL('kernel32', use_last_error=True)
    k32.CreateFileW.restype = ctypes.c_void_p
    handle = k32.CreateFileW(ctypes.c_wchar_p(path), GENERIC_READ, FILE_SHARE_READ, None,
                             OPEN_EXISTING, 0, None)
    if handle in (None, ctypes.c_void_p(-1).value, 0xFFFFFFFFFFFFFFFF):
        raise OSError('CreateFileW failed: %s' % ctypes.get_last_error())
    return k32, handle


def release(k32, handle):
    k32.CloseHandle(ctypes.c_void_p(handle))


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    shutil.rmtree(SRC, ignore_errors=True)
    os.makedirs(SRC, exist_ok=True)
    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark'}, fh)

    v1 = os.path.join(SRC, '%s-1.0.0.jar' % PLUGIN)
    v2 = os.path.join(SRC, '%s-2.0.0.jar' % PLUGIN)
    other = os.path.join(SRC, '%s-0.1.0.jar' % OTHER)
    make_jar(v1, PLUGIN, '1.0.0', 'build 1.0.0')
    make_jar(v2, PLUGIN, '2.0.0', 'build 2.0.0')
    make_jar(other, OTHER, '0.1.0', 'bystander')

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
        time.sleep(1.5)

        print('--- 1.0.0 first ---')
        print(' ', import_jar(ws, v1))
        print(' ', everything(PROFILE, PLUGIN))

        print('--- 2.0.0 on top (upgrade) ---')
        print(' ', import_jar(ws, v2))
        left = jars(PROFILE, PLUGIN)
        print('  jars:', left, ' marker:', marker_of(PROFILE, PLUGIN))
        if left != ['%s-2.0.0.jar' % PLUGIN]:
            problems.append('upgrade left %s' % left)
        if marker_of(PROFILE, PLUGIN) != 'build 2.0.0':
            problems.append('the jar on disk is not the 2.0.0 build')

        # A plugin folder is not only jars: `bridgetap-replays` keeps a `data/replays` tree in its own
        # folder, so anything that sweeps the directory has to leave subdirectories alone.
        # 插件目录里不只有 jar：`bridgetap-replays` 就在自己的目录里放 `data/replays`，所以任何扫这个
        # 目录的代码都必须放过子目录。
        data_dir = os.path.join(plugin_dir(PROFILE, PLUGIN), 'data')
        os.makedirs(data_dir, exist_ok=True)
        with open(os.path.join(data_dir, 'keep.txt'), 'w') as fh:
            fh.write('a recording')

        # A plugin folder is not only jars: `bridgetap-replays` keeps a `data/replays` tree in its own
        # folder, so anything that sweeps the directory has to leave subdirectories alone.
        # 插件目录里不只有 jar：`bridgetap-replays` 就在自己的目录里放 `data/replays`，所以任何扫这个
        # 目录的代码都必须放过子目录。
        data_dir = os.path.join(plugin_dir(PROFILE, PLUGIN), 'data')
        os.makedirs(data_dir, exist_ok=True)
        with open(os.path.join(data_dir, 'keep.txt'), 'w') as fh:
            fh.write('a recording')

        print('--- 1.0.0 again (downgrade) ---')
        print(' ', import_jar(ws, v1))
        left = jars(PROFILE, PLUGIN)
        print('  jars:', left, ' marker:', marker_of(PROFILE, PLUGIN))
        if left != ['%s-1.0.0.jar' % PLUGIN]:
            problems.append('downgrade left %s' % left)
        if not os.path.isfile(os.path.join(data_dir, 'keep.txt')):
            problems.append('the replacement deleted a subdirectory of the plugin folder')
        if not os.path.isfile(os.path.join(data_dir, 'keep.txt')):
            problems.append('the replacement deleted a subdirectory of the plugin folder')

        print('--- an unrelated plugin, then another round ---')
        print(' ', import_jar(ws, other))
        with open(os.path.join(plugin_dir(PROFILE, PLUGIN), 'state.json'), 'w') as fh:
            json.dump({'enabled': False}, fh)
        print(' ', import_jar(ws, v2))
        print('  probe :', everything(PROFILE, PLUGIN))
        print('  other :', jars(PROFILE, OTHER))
        if jars(PROFILE, OTHER) != ['%s-0.1.0.jar' % OTHER]:
            problems.append('the other plugin lost its jar: %s' % jars(PROFILE, OTHER))
        state = json.load(open(os.path.join(plugin_dir(PROFILE, PLUGIN), 'state.json')))
        if state.get('enabled') is not False:
            problems.append('the replacement switched a disabled plugin on: %s' % state)

        listing = as_dict(ev(ws, "window.bridge.listPlugins()"))
        rows = [row for row in (listing.get('plugins') or listing.get('rows') or [])
                if row.get('id') == PLUGIN]
        print('  rows for %s: %d' % (PLUGIN, len(rows)))
        if len(rows) != 1:
            problems.append('the list shows %d rows for one plugin' % len(rows))

        print('--- an old build held open by "the game" ---')
        target = os.path.join(plugin_dir(PROFILE, PLUGIN), '%s-2.0.0.jar' % PLUGIN)
        before = everything(PROFILE, PLUGIN)
        k32, handle = hold_without_share_delete(target)
        try:
            answer = import_jar(ws, v1)
            print(' ', answer)
            if answer.get('ok'):
                problems.append('a locked jar was replaced anyway')
            if not str(answer.get('error', '')).startswith('in use:'):
                problems.append('unhelpful refusal: %s' % answer.get('error'))
            after = everything(PROFILE, PLUGIN)
            print('  before:', before)
            print('  after :', after)
            if after != before:
                problems.append('the refused import changed the folder: %s -> %s' % (before, after))
        finally:
            release(k32, handle)

        print('--- same import after the handle is gone ---')
        print(' ', import_jar(ws, v1))
        left = jars(PROFILE, PLUGIN)
        print('  jars:', left)
        if left != ['%s-1.0.0.jar' % PLUGIN]:
            problems.append('the retry did not land: %s' % left)

        ws.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=8)
        except subprocess.TimeoutExpired:
            proc.kill()

    print()
    if problems:
        for problem in problems:
            print('FAILED  ' + problem)
        sys.exit(1)
    print('OK: one jar per plugin, through upgrade, downgrade and a locked file')


if __name__ == '__main__':
    main()
