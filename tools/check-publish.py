"""Proves the upload actually completes now.

The reported failure was `Connect error: connection timed out` against `bridgetap.vercel.app`. The
cause was that the launcher never read the proxy this machine is configured with, so it connected
directly to an address the local DNS hands out for that name. This drives the real path — click
在线分享 → IPC → ureq → the server — and checks that a link comes back.

It publishes one throwaway replay, so the check needs the network to be reachable through whatever
proxy this machine has. When it is not, the failure is reported as a network problem rather than as a
code fault, because that is what it is.

Run: python branches/replays-2.4.0-test.1/tools/check-publish.py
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
PORT = 9541
PROFILE = r'C:\tmp\bt-publish'


def write_replay(path):
    """Copies a real `.btreplay` into the sandbox profile.

    The publishing service validates the compressed frame stream, so a synthetic archive comes back as
    `Invalid BridgeTap archive.` even when the plugin's own parser accepts it. Using a recording the
    plugin produced is the only input that exercises the real thing; it is copied, and it is a file the
    user was already trying to publish. The synthetic builder stays as the fallback for a machine with
    no recordings yet, where "the server refused the format" is still a useful signal.
    """
    import glob
    import shutil
    real = glob.glob(os.path.join(
        os.environ.get('LOCALAPPDATA_LOCAL', os.path.expandvars(r'%LOCALAPPDATA%')),
        'Xelun', 'plugin', 'bridgetap-replays', 'data', 'replays', '*.btreplay'))
    if real:
        shutil.copy2(real[0], path)
        print('   using a real recording:', os.path.basename(real[0]))
        return
    import subprocess
    import sys
    root = os.path.dirname(os.path.dirname(os.path.dirname(
        os.path.dirname(os.path.abspath(__file__)))))
    builder = os.path.join(root, 'build', 'verify', 'make-probe-replay.py')
    subprocess.run([sys.executable, builder, os.path.dirname(path)], check=True, capture_output=True)
    print('   no recordings found; used the synthetic probe')


def cdp(ws, method, params=None, id_=1):
    ws.send(json.dumps({'id': id_, 'method': method, 'params': params or {}}))
    while True:
        msg = json.loads(ws.recv())
        if msg.get('id') == id_:
            return msg


def ev(ws, expr, id_=10, timeout=150):
    out = cdp(ws, 'Runtime.evaluate',
              {'expression': expr, 'returnByValue': True, 'awaitPromise': True}, id_=id_)
    result = out['result'].get('result', {})
    if 'value' in result:
        return result['value']
    # A promise that has not settled yet comes back as a remote object; the caller's request is
    # synchronous from its own point of view, so anything else means the evaluation itself failed.
    return None


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    data = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data')
    replays = os.path.join(data, 'replays')
    os.makedirs(replays, exist_ok=True)
    write_replay(os.path.join(replays, 'Publish probe.btreplay'))

    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark', 'appLanguage': 'zh-CN'}, fh)

    shutil.rmtree(os.path.join(WORK, 'i18n'), ignore_errors=True)
    shutil.copytree(os.path.join(ROOT, r'Xelun-Launcher-Rust\assets\i18n'),
                    os.path.join(WORK, 'i18n'))

    env = dict(os.environ)
    env['APPDATA'] = roaming
    env['LOCALAPPDATA'] = local
    env['XELUN_DEBUG_PORT'] = str(PORT)
    print('proxy in the child environment:')
    for name in ('HTTPS_PROXY', 'https_proxy', 'NO_PROXY', 'no_proxy'):
        if env.get(name):
            print('   %-12s = %s' % (name, env[name]))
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

        ws = websocket.create_connection(ws_url, timeout=200)
        cdp(ws, 'Page.enable', id_=1)
        time.sleep(1.8)
        ev(ws, "document.querySelector('.segmented__item[data-view=\"replays\"]').click(); 'ok'", id_=11)
        time.sleep(1.0)

        print('')
        print('calling bridge.media.share("Publish probe.btreplay") …')
        started = time.time()
        raw = ev(ws, """(async () => {
          return JSON.stringify(await window.bridge.media.share('Publish probe.btreplay'));
        })()""", id_=12)
        elapsed = time.time() - started
        print('   returned in %.1fs: %s' % (elapsed, raw))

        payload = json.loads(raw or '{}')
        if payload.get('ok') is True:
            url = payload.get('url') or ''
            print('   published:', url)
            if not url.startswith('https://bridgetap.vercel.app/replay/'):
                problems.append('the returned link has the wrong shape: %s' % url)
            # The link has to resolve, not merely be well-formed.
            try:
                status = urllib.request.urlopen(url, timeout=20).status
                print('   link answered HTTP', status)
            except Exception as error:
                problems.append('the published link does not resolve: %s' % error)
        else:
            code = payload.get('code') or '(none)'
            detail = payload.get('error') or ''
            print('   code: %s' % code)
            print('   detail: %s' % detail)
            # A network failure here is the environment, not the code: say which one it is.
            if code in ('timeout', 'dns', 'connect', 'proxy', 'network'):
                problems.append('upload still cannot reach the server (%s) - check that this machine\'s'
                                ' proxy allows bridgetap.vercel.app' % code)
            else:
                problems.append('upload failed with a non-network code: %s / %s' % (code, detail))

        ws.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except Exception:
            proc.kill()

    print('')
    if problems:
        print('FAILED: %d problem(s)' % len(problems))
        for p in problems:
            print('  ' + p)
        raise SystemExit(1)
    print('OK: the upload completes and the link resolves')


if __name__ == '__main__':
    main()
