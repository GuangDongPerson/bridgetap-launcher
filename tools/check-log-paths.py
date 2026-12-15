"""Where the launcher's logs actually land after the move.

Checks, against a scratch profile:

  1. `%LOCALAPPDATA%\\Xelun\\logs\\launcher.log` is written and `%APPDATA%\\Xelun\\launcher.log` is not.
  2. A pre-existing `launcher.log` in the old place is carried over once, contents intact, and the
     old path is gone afterwards.
  3. Legacy runtime logs are moved once: shared logs to `logs/`, BridgeTap's HUD logs to
     `plugin\\bridgetap\\logs\\`, and `agent.log` stays untouched in the root.
  4. The folder is created when missing — that is the run in step 1, which starts from an empty
     profile.
  5. `agent.log` still sits at the top level of the local folder, untouched.
  6. The exported zip contains the root, shared `logs/` and each plugin's own `logs/`.

The `.zip` in step 6 really is written to the Desktop (that is what the feature does); the test
deletes it again on the way out.

Run: python branches/replays-2.4.0-test.1/tools/check-log-paths.py
"""
import glob
import json
import os
import shutil
import socket
import subprocess
import sys
import time
import urllib.request
import zipfile

try:
    import websocket

    def open_ws(url):
        return websocket.create_connection(url, timeout=60)
except ImportError:
    from websockets.sync.client import connect

    def open_ws(url):
        return connect(url, open_timeout=60)

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..'))
WORK = r'C:\tmp\bt-workbench-run'
EXE = os.environ.get('BT_TEST_EXE') or os.path.join(WORK, 'Xelun.exe')
PORT = int(os.environ.get('BT_TEST_PORT', '9601'))
PROFILE = os.environ.get('BT_TEST_PROFILE', r'C:\tmp\bt-logs-profile-v2')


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


def wait_for_bridge(ws):
    last = ''
    for _ in range(75):
        try:
            if ev(ws, "Boolean(window.bridge && window.bridge.exportLogs)", id_=29):
                return
        except SystemExit as error:
            last = str(error)
        time.sleep(0.2)
    raise SystemExit('window.bridge never became ready (%s)' % last)


def window_handle(pid):
    """The visible top-level window of `pid`, or None. `WM_ACTIVATE` only comes from the real window
    procedure, so the message log can only be exercised with a real activate/minimise/restore."""
    import ctypes
    from ctypes import wintypes

    user32 = ctypes.windll.user32
    found = []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)
    def callback(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            found.append(hwnd)
        return True

    user32.EnumWindows(callback, 0)
    return found[0] if found else None


def poke_window(pid):
    """Minimise then restore: both are `WM_SYSCOMMAND`/`WM_ACTIVATE` traffic."""
    import ctypes

    user32 = ctypes.windll.user32
    hwnd = window_handle(pid)
    if not hwnd:
        return False
    user32.ShowWindow(hwnd, 6)      # SW_MINIMIZE
    time.sleep(0.4)
    user32.ShowWindow(hwnd, 9)      # SW_RESTORE
    time.sleep(0.2)
    # Posted straight into the queue: the hook sees exactly the messages it is meant to log, without
    # depending on where the pointer happens to be.
    # 直接投进消息队列：hook 看到的正是它要记录的那几条，不指望指针恰好停在哪里。
    for message in (0x0084, 0x0006, 0x0112):
        user32.PostMessageW(hwnd, message, 0, 0)
    return True


def launch(extra=None):
    env = dict(os.environ)
    env.update(extra or {})
    env['APPDATA'] = os.path.join(PROFILE, 'roaming')
    env['LOCALAPPDATA'] = os.path.join(PROFILE, 'localappdata')
    env['TEMP'] = env['TMP'] = os.path.join(PROFILE, 'temp')
    os.makedirs(env['TEMP'], exist_ok=True)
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
    ws = open_ws(ws_url)
    cdp(ws, 'Page.enable', id_=1)
    time.sleep(1.8)
    return proc, ws


def close(proc, ws):
    try:
        ws.close()
    except Exception:
        pass
    if os.name == 'nt':
        # WebView2 children can outlive a bare TerminateProcess and keep serving debug pages for a
        # deleted profile. Kill the whole test tree, then wait for the debug port to be released.
        subprocess.run(['taskkill', '/PID', str(proc.pid), '/T', '/F'],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    else:
        proc.terminate()
    try:
        proc.wait(timeout=8)
    except subprocess.TimeoutExpired:
        proc.kill()
    for _ in range(40):
        with socket.socket() as probe_socket:
            if probe_socket.connect_ex(('127.0.0.1', PORT)) != 0:
                break
        time.sleep(0.1)
    time.sleep(1.0)


def local(*parts):
    return os.path.join(PROFILE, 'localappdata', 'Xelun', *parts)


def roaming(*parts):
    return os.path.join(PROFILE, 'roaming', 'Xelun', *parts)


def desktop():
    return os.path.join(os.path.expanduser('~'), 'Desktop')


def prepare(with_old_log):
    shutil.rmtree(os.path.join(PROFILE, 'localappdata', 'Xelun'), ignore_errors=True)
    shutil.rmtree(os.path.join(PROFILE, 'roaming', 'Xelun'), ignore_errors=True)
    shutil.rmtree(os.path.join(PROFILE, 'temp'), ignore_errors=True)
    for d in (os.path.join(PROFILE, 'roaming', 'Xelun'), os.path.join(PROFILE, 'localappdata', 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(roaming('settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark', 'appLanguage': 'zh-CN'}, fh)
    if with_old_log:
        with open(roaming('launcher.log'), 'w', encoding='utf-8') as fh:
            fh.write('old-build line\n')
            fh.write('x' * (1024 * 1024 + 64))  # over the 1 MiB rotation limit


def write_text(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w', encoding='utf-8') as fh:
        fh.write(text)


def read_text(path):
    if not os.path.isfile(path):
        return ''
    with open(path, encoding='utf-8', errors='replace') as fh:
        return fh.read()


def main():
    with socket.socket() as probe_socket:
        if probe_socket.connect_ex(('127.0.0.1', PORT)) == 0:
            raise SystemExit('port %d is already in use' % PORT)

    problems = []

    # One clean profile carries every pre-unification shape at once: old launcher log in %APPDATA%,
    # shared runtime logs in the root, BridgeTap HUD logs in the root, the vanilla game mirror,
    # the old %TEMP% message log, and the agent.log exception.
    prepare(True)
    shared_legacy = {
        'hook.log': 'old shared hook\n',
        'inject-native.log': 'old native payload\n',
        'injector.log': 'old injector\n',
        'inject.log': 'old java injector\n',
    }
    for name, text in shared_legacy.items():
        write_text(local(name), text)
    plugin_legacy = {
        'hud.log': 'old hud\n',
        'hud-phase.log': 'old hud phase\n',
    }
    for name, text in plugin_legacy.items():
        write_text(local(name), text)
    write_text(os.path.join(PROFILE, 'roaming', '.minecraft', 'logs', 'bridgetap.log'),
               'old game mirror\n')
    write_text(os.path.join(PROFILE, 'temp', 'xelun-msg.log'), 'old msg\n')
    write_text(local('agent.log'), 'root agent exception\n')
    write_text(local('plugin', 'bridgetap-replays', 'logs', 'plugin.log'), 'replays plugin\n')

    archive = None
    proc, ws = launch({'XELUN_MSGLOG': '1'})
    try:
        wait_for_bridge(ws)
        poked = poke_window(proc.pid)
        print('msg log: poked the window=%s' % poked)
        time.sleep(1.2)
        answer = ev(ws, "window.bridge.exportLogs().then((r) => JSON.stringify(r))", id_=30)
        print('export: %s' % answer)
        data = json.loads(answer) if answer else {}
        archive = data.get('file')
    finally:
        close(proc, ws)

    # Launcher log: moved out of roaming, rotated inside logs/ because the fixture exceeded 1 MiB.
    carried = local('logs', 'launcher.old.log')
    body = read_text(carried)
    fresh = local('logs', 'launcher.log')
    print('launcher rotate+move: old=%s keeps-old-line=%s new-size=%s old-path-gone=%s'
          % (os.path.isfile(carried), 'old-build line' in body,
             os.path.getsize(fresh) if os.path.isfile(fresh) else -1,
             not os.path.isfile(roaming('launcher.log'))))
    if 'old-build line' not in body:
        problems.append('the pre-existing launcher.log was not carried over and rotated in logs/')
    if os.path.isfile(roaming('launcher.log')):
        problems.append('the old launcher.log was left behind after the move')
    if not os.path.isfile(fresh) or os.path.getsize(fresh) == 0:
        problems.append('the new logs/launcher.log was not created or is empty')
    elif os.path.getsize(fresh) > 1024 * 1024:
        problems.append('the live launcher log was not rotated at the size limit')
    if os.path.isfile(local('launcher.log')):
        problems.append('launcher.log landed next to agent.log instead of in logs/')

    # Every legacy runtime log moved to its owner's directory.
    for name, text in shared_legacy.items():
        dest = local('logs', name)
        if read_text(dest) != text or os.path.exists(local(name)):
            problems.append('%s was not moved from the root to logs/' % name)
    for name, text in plugin_legacy.items():
        dest = local('plugin', 'bridgetap', 'logs', name)
        if read_text(dest) != text or os.path.exists(local(name)):
            problems.append('%s did not move into plugin/bridgetap/logs/' % name)
    mirror = local('logs', 'bridgetap.log')
    mirror_old = os.path.join(PROFILE, 'roaming', '.minecraft', 'logs', 'bridgetap.log')
    if read_text(mirror) != 'old game mirror\n' or os.path.exists(mirror_old):
        problems.append('the legacy .minecraft/logs/bridgetap.log mirror was not adopted')
    msg_old = os.path.join(PROFILE, 'temp', 'xelun-msg.log')
    if not read_text(local('logs', 'xelun-msg.log')).startswith('old msg\n') or os.path.exists(msg_old):
        problems.append('the legacy %TEMP%/xelun-msg.log was not adopted')
    agent_body = read_text(local('agent.log')) + read_text(local('agent.log.1'))
    if ('root agent exception\n' not in agent_body
            or os.path.exists(local('logs', 'agent.log'))):
        problems.append('agent.log was moved out of its root exception path')
    print('legacy move: shared=%s plugin_hud=%s game_mirror=%s msg=%s'
          % (all(os.path.isfile(local('logs', n)) for n in shared_legacy),
             all(os.path.isfile(local('plugin', 'bridgetap', 'logs', n)) for n in plugin_legacy),
             os.path.isfile(mirror), os.path.isfile(local('logs', 'xelun-msg.log'))))

    # Export carries the root exception, shared logs and plugin logs without flattening their paths.
    if not archive or not os.path.isfile(archive):
        problems.append('the export produced no archive: %r' % archive)
    else:
        with zipfile.ZipFile(archive) as zf:
            names = zf.namelist()
        print('archive contents: %s' % names)
        if 'logs/launcher.log' not in names:
            problems.append('the archive does not contain logs/launcher.log: %s' % names)
        if 'agent.log' not in names and 'agent.log.1' not in names:
            problems.append('the archive does not contain the root agent log: %s' % names)
        for required in ('logs/injector.log', 'plugin/bridgetap/logs/hud.log',
                         'plugin/bridgetap-replays/logs/plugin.log'):
            if required not in names:
                problems.append('the archive does not contain %s: %s' % (required, names))
        try:
            os.remove(archive)
        except OSError:
            pass

    # The window-message log is written into the shared logs directory during the same launch.
    msg_log = local('logs', 'xelun-msg.log')
    print('msg log: exists=%s' % os.path.isfile(msg_log))
    if not os.path.isfile(msg_log):
        problems.append('xelun-msg.log was not written to logs/')
    if os.path.isfile(os.path.join(PROFILE, 'temp', 'xelun-msg.log')):
        problems.append('xelun-msg.log is still being written to the scratch %TEMP%')

    print()
    if problems:
        for problem in problems:
            print('FAILED  ' + problem)
        sys.exit(1)
    print('OK: shared logs are under logs/, plugin logs are in plugin/*/logs, agent.log stayed put')


if __name__ == '__main__':
    main()
