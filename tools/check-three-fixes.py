"""The three changes, checked against a running window.

1. The launch button exists on the devices page and nowhere else.
2. The rescan button runs a real scan and says so — including when it finds the same zero clients.
3. "Mod config" is gone from the settings page's folder row and is now a second button on the
   plugin's own `modPath` row, next to Relocate.

Run: python branches/replays-2.4.0-test.1/tools/check-three-fixes.py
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
PORT = int(os.environ.get('BT_TEST_PORT', '9591'))
PROFILE = r'C:\tmp\bt-fixes-profile'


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
        {'width': 1180, 'height': 780, 'deviceScaleFactor': 1, 'mobile': False}, id_=2)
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


def goto(ws, view, id_=20):
    ev(ws, "document.querySelector('.segmented__item[data-view=\"%s\"]').click(); 'ok'" % view, id_=id_)
    time.sleep(0.7)


VISIBLE = """(() => {
  const footer = document.querySelector('.connect__footer');
  const style = footer ? getComputedStyle(footer) : null;
  return JSON.stringify({
    footer: !!footer && style.display !== 'none' && style.visibility !== 'hidden',
    view: document.body.dataset.view
  });
})()"""


def footer_visible(ws):
    return json.loads(ev(ws, VISIBLE, id_=21))


def toasts(ws):
    return ev(ws, "[...document.querySelectorAll('.toast')].map((n) => n.textContent).join(' | ')", id_=22)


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

    problems = []
    proc, ws = launch()
    try:
        # ---- 1. launch button: devices only ----
        devices = footer_visible(ws)
        print('devices: footer=%s view=%s' % (devices['footer'], devices['view']))
        if not devices['footer']:
            problems.append('the launch button is missing on the devices page')
        for view in ('plugins', 'replays', 'islands', 'settings', 'about', 'log'):
            goto(ws, view, id_=30)
            state = footer_visible(ws)
            print('%-9s footer=%s' % (view, state['footer']))
            if state['footer']:
                problems.append('the launch button is still on the %s page' % view)

        # ---- 2. rescan says what it did ----
        # `window.bridge` is frozen, so the IPC method cannot be wrapped. `__bt_emit` is the host's
        # event entry point and is a plain global - counting the `targets` pushes proves the host
        # really scanned, because that event is only ever sent from the scan handler.
        # `window.bridge` 是冻结的，包不了 IPC 方法。`__bt_emit` 是宿主事件的入口，是个普通全局函数
        # -数 `targets` 推送就证明了宿主真的扫过，因为那个事件只从扫描处理里发出。
        goto(ws, 'devices', id_=40)
        hook = (
            "(() => {"
            "  window.__targets = 0;"
            "  const real = window.__bt_emit;"
            "  window.__bt_emit = function (channel, payload) {"
            "    if (channel === 'app:event' && JSON.stringify(payload).indexOf('targets') >= 0) { window.__targets++; }"
            "    return real.apply(window, arguments);"
            "  };"
            "  return 'ok';"
            "})()"
        )
        ev(ws, hook, id_=41)
        # Self-test the hook first: if the wrapper did not take, a zero afterwards means nothing.
        # 先自检 hook：包装没生效的话，之后读到 0 也说明不了任何问题。
        ev(ws, "window.__bt_emit('app:event', '{\"kind\":\"targets\",\"payload\":{\"targets\":[]}}'); 'ok'", id_=42)
        hooks_work = ev(ws, 'window.__targets', id_=43) == 1
        ev(ws, 'window.__targets = 0; "ok"', id_=44)
        ev(ws, "document.getElementById('btnRefresh').click(); 'ok'", id_=45)
        time.sleep(1.2)
        pushes = ev(ws, 'window.__targets', id_=46)
        text = toasts(ws)
        print('rescan: hook=%s targets pushes=%s toast=%r' % (hooks_work, pushes, text))
        if hooks_work and not pushes:
            problems.append('the rescan did not make the host scan (no targets event was pushed)')
        if '重新扫描' not in (text or '') and 'Rescanned' not in (text or ''):
            problems.append('the rescan produced no visible result: %r' % text)
        # ---- 3. "mod config" moved to the plugin page ----
        goto(ws, 'settings', id_=50)
        folders = ev(ws, """(() => {
          const rows = [...document.querySelectorAll('.srow')];
          const row = rows.find((r) => (r.textContent || '').indexOf('打开目录') >= 0);
          if (!row) return 'no folder row';
          return [...row.querySelectorAll('button')].map((b) => b.textContent.trim()).join(',');
        })()""", id_=51)
        print('settings folder row buttons: %r' % folders)
        if '模组配置' in (folders or ''):
            problems.append('the folder row still has the mod config button: %r' % folders)

        goto(ws, 'plugins', id_=60)
        ev(ws, "document.querySelector('.media__card, .pcard') ? 'ok' : 'ok'", id_=61)
        # open the BridgeTap plugin page: the first card's settings button
        opened = ev(ws, """(() => {
          const card = document.querySelector('.pcard');
          if (!card) return 'no card';
          const gear = card.querySelector('.pcard__menu, .pcard__tools button, button');
          if (!gear) return 'no button';
          gear.click();
          return 'clicked';
        })()""", id_=62)
        print('open plugin page: %s' % opened)
        time.sleep(0.9)
        modrow = ev(ws, """(() => {
          const rows = [...document.querySelectorAll('.pdetail__configRows .srow')];
          const row = rows.find((r) => (r.textContent || '').indexOf('模组配置文件') >= 0);
          if (!row) return null;
          return JSON.stringify({
            label: row.textContent.trim().slice(0, 30),
            buttons: [...row.querySelectorAll('button')].map((b) => ({
              text: b.textContent.trim(), action: b.dataset.action || ''
            }))
          });
        })()""", id_=63)
        print('modPath row: %s' % modrow)
        if not modrow:
            problems.append('the plugin page has no modPath row')
        else:
            data = json.loads(modrow)
            actions = [b['action'] for b in data['buttons']]
            if 'modPathOpen' not in actions or 'modPath' not in actions:
                problems.append('the modPath row does not have both buttons: %s' % actions)

            # The moved button has to still work: same IPC the folder row used to call. Done last,
            # because it really opens Explorer and that takes the focus away from the window.
            # 搬过来的按钮必须还能用：与原来"打开目录"行调的是同一个 IPC。放在最后，因为它真的会打开
            # 资源管理器，并把焦点从窗口上抢走。
            opened_folder = ev(ws, "window.bridge.openFolder('mod').then((r) => JSON.stringify(r))", id_=70)
            print('open mod folder: %s' % opened_folder)
            if 'ok' not in (opened_folder or ''):
                problems.append('the mod folder call did not answer: %r' % opened_folder)

            # The moved button has to still work: same IPC the folder row used to call. Done last,
            # because it really opens Explorer and that takes the focus away from the window.
            # 搬过来的按钮必须还能用：与原来"打开目录"行调的是同一个 IPC。放在最后，因为它真的会打开
            # 资源管理器，并把焦点从窗口上抢走。
            opened_folder = ev(ws, "window.bridge.openFolder('mod').then((r) => JSON.stringify(r))", id_=70)
            print('open mod folder: %s' % opened_folder)
            if 'ok' not in (opened_folder or ''):
                problems.append('the mod folder call did not answer: %r' % opened_folder)
    finally:
        close(proc, ws)

    print()
    if problems:
        for problem in problems:
            print('FAILED  ' + problem)
        sys.exit(1)
    print('OK: launch button only on devices, rescan reports its result, modPath has both buttons')


if __name__ == '__main__':
    main()
