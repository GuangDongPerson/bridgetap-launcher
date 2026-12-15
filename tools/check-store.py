"""Reads the store the way a user does: open it, install, uninstall, open it again.

What this checks, and why each point needs the real thing rather than a fixture assertion:

  1. Three entries parse out of a JSON index, in both languages, chosen by the launcher's own
     language setting — the same file, two runs, two languages.
  2. The version line is filled from GitHub after the list is on screen: the real example plugin
     resolves to its current tag, straight from the release it points at.
  3. Two broken entries — a link that is a repository page rather than a release, and a repository
     that does not exist — leave their own cards saying so, and the other cards are unaffected.
  4. Install, then uninstall, then open the store again: the card must read "安装" again. This is the
     regression this run exists for; the page used to keep its own set of "things I installed".
  5. The catalogue is re-read on every open: a row appended to the served file while the launcher is
     running shows up on the next visit, with no restart.

The index is served from loopback because the real one (`btl-plugins_store`) still holds a
placeholder; `XELUN_STORE_URL` exists for exactly this and is read only when set.

Run: python branches/replays-2.4.0-test.1/tools/check-store.py
"""
import base64
import http.server
import json
import os
import shutil
import socket
import subprocess
import sys
import threading
import time
import urllib.request

import websocket

ROOT = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1'
WORK = r'C:\tmp\bt-workbench-run'
EXE = os.environ.get('BT_TEST_EXE') or os.path.join(WORK, 'Xelun.exe')
PORT = int(os.environ.get('BT_TEST_PORT', '9531'))
# The catalogue needs its own port: the debug port above is spoken for by CDP.
# 目录需要自己的端口：上面那个调试端口已经被 CDP 占了。
STORE_PORT = PORT + 1
PROFILE = r'C:\tmp\bt-store-profile'
SHOTS = r'C:\tmp\bt-store-shots'

REAL = 'https://github.com/GuangDongPerson/SoundDeviceSelector-blc-lc/releases/latest'
ROOT_PAGE = 'https://github.com/GuangDongPerson/SoundDeviceSelector-blc-lc'
GHOST = 'https://github.com/GuangDongPerson/definitely-not-here-xyz/releases/latest'

# The entry class below is the one inside the released jar — that is the whole point: the card is
# matched to the installed plugin by this string, not by the display name.
# 下面这个入口类就是发行版 jar 里写的那个——这正是重点：卡片靠这个字符串对上已安装的插件，不是靠名字。
BASE_ROWS = [
        {
            'name': 'Sound Device Selector',
            'entry': 'com.daoke.snddev.SoundDeviceAgent',
            'release': REAL,
            'description': {
                'en': 'Switches the game between speaker and headset without restarting it.',
                'zh-CN': '不用重启游戏就能在扬声器和耳机之间切换。',
            },
        },
        {
            'name': 'Repository Page Only',
            'entry': 'com.example.repositorypage.Agent',
            'url': ROOT_PAGE,
            'description': {'en': 'Its link points at the repository, not a release.', 'zh-CN': '它的链接指向仓库，不是发行版。'},
        },
        {
            'name': 'Missing Repository',
            'entry': 'com.example.ghost.Agent',
            'release': GHOST,
            'description': {'en': 'The repository behind this link does not exist.', 'zh-CN': '这个链接背后的仓库并不存在。'},
        },
]

# Rebuilt at the start of every run: one run appends a row, and the next one must not inherit it.
# 每次运行开始时重建：某一次运行会追加一行，下一次不该继承它。
CATALOGUE = {'plugins': list(BASE_ROWS)}

# One requirement this launcher clears and one it cannot reach. Both links already name a tag, so
# neither row needs the network: the gate is a comparison, and a test of it should not wait on GitHub.
# 一个这个启动器够得着的要求，一个够不着。两条链接都已带 tag，所以两行都不需要联网：门槛是一次比较，
# 测它不该等 GitHub。
GATE_ROW_OK = {
    'name': 'Runs On Anything',
    'entry': 'com.example.gate.ok',
    'release': 'https://github.com/GuangDongPerson/SoundDeviceSelector-blc-lc/releases/tag/v1.0.0',
    'minLauncher': '0.0.1',
    'description': {'en': 'Wants any launcher at all.', 'zh-CN': '任何启动器都能装。'},
}

GATE_ROW_TOO_NEW = {
    'name': 'Needs A Newer Launcher',
    'entry': 'com.example.gate.blocked',
    'release': 'https://github.com/GuangDongPerson/SoundDeviceSelector-blc-lc/releases/tag/v1.0.0',
    'minLauncher': '99.0.0',
    'description': {'en': 'Wants a launcher that does not exist yet.', 'zh-CN': '要求的启动器还没发布。'},
}

LATE_ROW = {
    'name': 'Published While You Watched',
    'entry': 'com.example.late.Agent',
    'release': 'https://github.com/o/r/releases/tag/v0.1',
    'description': {'en': 'Added to the file after the launcher started.', 'zh-CN': '启动器已经跑起来之后才加进文件的。'},
}

READ = """(() => {
  const page = document.querySelector('.view.is-active');
  const cards = [...page.querySelectorAll('.scard')];
  return JSON.stringify(cards.map((card) => {
    const version = card.querySelector('.scard__version');
    const buttons = [...card.querySelectorAll('.scard__actions button')];
    return {
      id: card.dataset.id,
      name: card.querySelector('.scard__name')?.textContent || '',
      desc: card.querySelector('.scard__desc')?.textContent || '',
      version: version?.textContent || '',
      versionTitle: version?.title || '',
      // Every button in the action area, in DOM order: [remove, update] is the order the card has to
      // produce, so reading them as a list is what proves "remove on the left".
      // 动作区里的每一个按钮，按 DOM 顺序：[删除, 更新] 就是卡片必须给出的顺序，所以按列表读出来
      // 正是"删除在左"的证据。
      buttons: buttons.map((b) => b.textContent),
      button: buttons[0]?.textContent || '',
      disabled: buttons[0] ? buttons[0].disabled : null,
      local: card.querySelector('.scard__local')?.textContent || '',
      // The sentence that replaces the buttons, and whether the card holds a <button> at all — the
      // requirement is that the element is *gone*, not hidden or disabled.
      // 顶替按钮的那句话，以及卡片里到底还有没有 <button>——要求是那个元素**没了**，不是藏起来或禁用。
      requires: card.querySelector('.scard__requires')?.textContent || '',
      anyButton: !!card.querySelector('button')
    };
  }));
})()"""


class QuietHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith('/plugins.json'):
            body = json.dumps(CATALOGUE).encode()
            self.send_response(200)
            self.send_header('Content-Type', 'application/json')
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        self.send_error(404)

    def log_message(self, *args):
        pass


def serve(port):
    server = http.server.ThreadingHTTPServer(('127.0.0.1', port), QuietHandler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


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


def read_cards(ws):
    raw = ev(ws, READ)
    return json.loads(raw) if isinstance(raw, str) else raw


def first_buttons(rows):
    """The action buttons on the first card, or None while the page has no cards yet.

    <p>Re-opening the store empties the page for a moment while the cloud answers. A predicate that
    indexes rows[0] unconditionally turns that ordinary moment into an IndexError, which reads as a
    broken test rather than a page that is still loading.
    """
    return rows[0].get('buttons') if rows else None


def wait_for(ws, predicate, what, timeout=60.0):
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        last = read_cards(ws)
        if predicate(last):
            return last
        time.sleep(0.4)
    raise SystemExit('%s: gave up, last cards = %s' % (what, json.dumps(last, ensure_ascii=False)))


def open_store(ws):
    """Leaves the store page and comes back through the button, like a user would."""
    ev(ws, "document.getElementById('btnStoreBack').click(); 'ok'", id_=50)
    time.sleep(0.4)
    ev(ws, "document.getElementById('btnPluginStore').click(); 'ok'", id_=51)


def set_local_version(plugin_id, version):
    """Rewrite the installed descriptor's version.

    <p>The only way to make the cloud legitimately ahead without publishing a second release: the
    card compares the cloud tag against whatever the installed descriptor says, so lowering the local
    side is the same question asked from the other end. It is also what a user on an old build looks
    like to the store.
    """
    path = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', plugin_id, 'plugin.json')
    with open(path, encoding='utf-8') as fh:
        data = json.load(fh)
    data['version'] = version
    with open(path, 'w', encoding='utf-8') as fh:
        json.dump(data, fh, ensure_ascii=False)


def plugin_jars():
    root = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin')
    found = []
    for base, _dirs, files in os.walk(root):
        found += [os.path.join(base, name) for name in files if name.lower().endswith('.jar')]
    return sorted(os.path.basename(path) for path in found)


PROGRESS = """(() => {
  const card = document.querySelector('.view.is-active .scard');
  const box = card && card.querySelector('.scard__progress');
  if (!box) return null;
  const foot = card.querySelector('.scard__foot');
  const fill = box.querySelector('.scard__bar > i');
  return JSON.stringify({
    pct: box.querySelector('.scard__pct')?.textContent || '',
    size: box.querySelector('.scard__size')?.textContent || '',
    speed: box.querySelector('.scard__speed')?.textContent || '',
    width: fill ? fill.style.width : '',
    done: box.classList.contains('is-done'),
    empty: box.querySelector('.scard__bar')?.classList.contains('is-unknown') || false,
    footOpacity: foot ? getComputedStyle(foot).opacity : '',
    boxOpacity: getComputedStyle(box).opacity,
    footHidden: card.dataset.phase === 'downloading'
  });
})()"""


FADE_TEMPLATE = """(async () => {
  const frames = [];
  const t0 = performance.now();
  await new Promise((done) => {
    function step() {
      const card = document.querySelector('.view.is-active .scard');
      const foot = card && card.querySelector('.scard__foot');
      const box = card && card.querySelector('.scard__progress');
      frames.push([
        Math.round(performance.now() - t0),
        foot ? Number(getComputedStyle(foot).opacity) : null,
        box ? Number(getComputedStyle(box).opacity) : null
      ]);
      if (performance.now() - t0 < __MS__) requestAnimationFrame(step);
      else done();
    }
    requestAnimationFrame(step);
  });
  return JSON.stringify(frames);
})()"""


def fade_js(ms):
    """The frame sampler, for `ms` milliseconds."""
    return FADE_TEMPLATE.replace('__MS__', str(int(ms)))


def watch_progress(ws, timeout=45.0):
    """Sample the card while an install runs, until the finished state has been seen.

    Returns every distinct sample. The bar is only on screen for as long as the download plus the
    hold, so this polls quickly — a percentage that appears and disappears inside 300 ms is exactly
    what a human would miss and a `wait_for` at 400 ms intervals would too.
    """
    samples = []
    started = time.time()
    while time.time() - started < timeout:
        raw = ev(ws, PROGRESS, id_=62)
        if raw:
            sample = json.loads(raw) if isinstance(raw, str) else raw
            if not samples or sample != samples[-1]:
                samples.append(sample)
            if sample.get('done'):
                return samples
        time.sleep(0.05)
    return samples


def reset_profile():
    """Clear the state the store is made of, without touching the browser's own cache.

    <p>The whole profile is a few hundred WebView cache files by the second run, and deleting all of
    them trips the host's bulk-delete guard (and fails, which then leaves last run's installed plugin
    behind and makes every assertion downstream read the wrong state). What this test actually owns
    is two paths: the plugin folder and `settings.json`. Those are small, deletable, and complete —
    a plugin that is not in the folder is not installed, whatever else the profile remembers.

    <p>全量删除整个 profile 到第二轮就有几百个 WebView 缓存文件，会撞上主机的批量删除保护（并且失败，
    于是上一轮装好的插件留在原地，后面每条断言都在读错的状态）。这个测试真正拥有的只有两条路径：插件
    目录和 `settings.json`。它们很小、删得掉、而且是完整的——不在目录里的插件就是没装，profile 里
    还记得别的什么都无关。
    """
    shutil.rmtree(os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin'), ignore_errors=True)
    settings = os.path.join(PROFILE, 'roaming', 'Xelun', 'settings.json')
    if os.path.exists(settings):
        os.remove(settings)


def run_once(language, expected_zh, cycle=False):
    CATALOGUE['plugins'] = list(BASE_ROWS)
    reset_profile()
    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark', 'appLanguage': language}, fh)

    env = dict(os.environ)
    env['APPDATA'] = roaming
    env['LOCALAPPDATA'] = local
    env['XELUN_DEBUG_PORT'] = str(PORT)
    env['XELUN_STORE_URL'] = 'http://127.0.0.1:%d/plugins.json' % STORE_PORT
    proc = subprocess.Popen([EXE], cwd=WORK, env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    problems = []
    try:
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
        time.sleep(1.5)
        cdp(ws, 'Emulation.setDeviceMetricsOverride',
            {'width': 1080, 'height': 760, 'deviceScaleFactor': 1, 'mobile': False}, id_=2)

        ev(ws, "document.querySelector('.segmented__item[data-view=\"plugins\"]').click(); 'ok'", id_=3)
        time.sleep(0.8)
        ev(ws, "document.getElementById('btnPluginStore').click(); 'ok'", id_=4)

        cards = wait_for(ws, lambda rows: len(rows) == 3, 'three cards from the catalogue')
        print('--- %s: %d cards ---' % (language, len(cards)))

        # The version pass is a second round trip; wait until the two that have a link have answered.
        # The card whose link was refused has no version slot at all, which is settled by definition.
        # 版本那一轮是第二次往返；等到"有链接的那两张"都答了就行。链接被拒的那张根本没有版本位，
        # 那本身就是已定状态。
        def settled(rows):
            by = {row['name']: row for row in rows}
            real = by.get('Sound Device Selector', {}).get('version', '')
            ghost = by.get('Missing Repository', {}).get('version', '')
            pending = ('', '读取版本…', 'Checking version…')
            return real.startswith('v') and ghost not in pending and ghost != ''

        cards = wait_for(ws, settled, 'the version answers')
        for row in cards:
            print('   %-24s %-10s %-20s %s%s' % (
                row['name'][:24], row['version'], row['desc'][:20], row['button'],
                '' if not row['versionTitle'] else '  [%s]' % row['versionTitle'][:36]))

        shot = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=42)
        os.makedirs(SHOTS, exist_ok=True)
        with open(os.path.join(SHOTS, 'store-%s.png' % language), 'wb') as fh:
            fh.write(base64.b64decode(shot['result']['data']))

        by_name = {row['name']: row for row in cards}
        real = by_name.get('Sound Device Selector') or {}
        if not real.get('version', '').startswith('v'):
            problems.append('the real plugin did not resolve to a tag: %s' % real.get('version'))
        desc = real.get('desc', '')
        if expected_zh:
            if '不用重启游戏' not in desc:
                problems.append('Chinese UI did not get the Chinese description: %r' % desc)
            if real.get('button') != '安装':
                problems.append('Chinese UI button reads %r' % real.get('button'))
        else:
            if 'Switches the game' not in desc:
                problems.append('English UI did not get the English description: %r' % desc)
            if real.get('button') != 'Install':
                problems.append('English UI button reads %r' % real.get('button'))

        bad = by_name.get('Repository Page Only') or {}
        if bad.get('button') not in ('链接不是发行版', 'Link is not a release'):
            problems.append('a repository link was not refused: %r' % bad.get('button'))
        if bad.get('disabled') is not True:
            problems.append('the refused card still has a live install button')

        ghost = by_name.get('Missing Repository') or {}
        if ghost.get('version') not in ('版本未知', 'Version unknown'):
            problems.append('a missing repository did not read as unknown: %r' % ghost.get('version'))
        if not ghost.get('versionTitle'):
            problems.append('the unknown version carries no reason for the log')
        if ghost.get('button') not in ('安装', 'Install'):
            problems.append('a missing repository took its own card down: %r' % ghost.get('button'))

        if cycle:
            problems += cycle_store(ws, language)

        ws.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=8)
        except subprocess.TimeoutExpired:
            proc.kill()
        time.sleep(0.6)
    return problems


def cycle_store(ws, language):
    """Install, uninstall, re-open: the card has to come back to "install".

    Also appends a row to the served catalogue and re-opens, which only shows up if the page really
    re-reads the file on every visit.

    A `wait_for` that gives up raises `SystemExit`, which is right for "the store never appeared" but
    wrong here: each of these waits is one assertion, and one assertion failing must not abandon the
    rest of the run. So they are translated into problems.
    """
    problems = []
    try:
        _cycle_store(ws, language, problems)
    except SystemExit as failure:
        # Whatever was already found is kept: a run that fails late still has to report the earlier
        # failures, or the one line that broke hides the two it was meant to prove.
        # 已经查到的都留下：晚一步失败的运行仍然要报出更早的那些失败，否则"只报一条"会把本来要证明的
        # 那两条盖掉。
        problems.append('%s' % failure)
    return problems


def _cycle_store(ws, language, problems):
    english = language == 'en'
    install_label = 'Install' if english else '安装'
    remove_label = 'Remove' if english else '删除插件'
    update_label = 'Update' if english else '更新'

    # 1. install the real plugin from its release, watching the card while it downloads
    ev(ws, "document.querySelectorAll('.scard')[0].querySelector('.scard__install').click(); 'ok'", id_=60)
    # Frame by frame for the length of the swap. A jump would give a straight 1 → 0; a transition
    # gives values in between, and those are the only proof that the switch is animated rather than
    # instant — the settled state is identical either way.
    # 按帧采样整个互换过程。硬切会给出 1 → 0 的直线；过渡会给出中间值，而那是"切换是动画而不是瞬变"的
    # 唯一证据——两种情况下最终状态长得一模一样。
    fade = ev(ws, fade_js(420), id_=65)
    fade = json.loads(fade) if isinstance(fade, str) else fade
    middle = [f for f in fade if f[1] is not None and 0.05 < f[1] < 0.95]
    print('   swap frames: %d (%d with the foot part-way out), first/last foot=%s/%s'
          % (len(fade), len(middle),
             fade[0][1] if fade else '-', fade[-1][1] if fade else '-'))
    if not middle:
        problems.append('the foot disappeared in one step, not over a transition')
    # A quarter of a second after the click the swap has finished and the bar is at full opacity —
    # the one moment that is deterministic, because the bar is painted before the first byte is asked
    # for. (A capture taken when "done" is observed lands during the fade back, which photographs as
    # an empty card: both layers are mid-transition.)
    # 点下去四分之一秒后，互换已完成、进度条全不透明——这是唯一确定的一刻，因为进度条在要第一个字节
    # 之前就画好了。（在观察到"完成"时截图会落在淡回的过程中，拍出来是一张空卡片：两层都在过渡中途。）
    time.sleep(0.25)
    shot = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=64)
    os.makedirs(SHOTS, exist_ok=True)
    with open(os.path.join(SHOTS, 'store-progress-%s.png' % language), 'wb') as fh:
        fh.write(base64.b64decode(shot['result']['data']))
    samples = watch_progress(ws)
    percentages = [s for s in samples if s['pct'].endswith('%')]
    finished = [s for s in samples if s['done']]
    # The way back, sampled from the moment "done" was seen: the finished bar is held 700 ms and the
    # swap takes another 240, so 1.6 s of frames has to contain the middle of that fade.
    # 回去的那一段，从看到"done"那一刻开始采样：完成的进度条要停 700 毫秒，互换再花 240，所以 1.6 秒
    # 的帧里必然包含那次淡回的中段。
    back = ev(ws, fade_js(1600), id_=66)
    back = json.loads(back) if isinstance(back, str) else back
    print('   progress samples: %d (%d with a percentage, %d finished)'
          % (len(samples), len(percentages), len(finished)))
    for sample in (samples[0], samples[len(samples) // 2], samples[-1]) if samples else []:
        print('     %-8s %-22s %-10s foot=%s' % (
            sample['pct'], sample['size'], sample['speed'], sample['footOpacity']))
    if not samples:
        problems.append('no progress bar ever appeared for the install')
    else:
        first = samples[0]
        if first['footOpacity'] != '0':
            problems.append('the author line and button were not hidden: opacity %s' % first['footOpacity'])
        if first['boxOpacity'] != '1':
            problems.append('the progress bar was not faded in: opacity %s' % first['boxOpacity'])
        if not first['footHidden']:
            problems.append('the card was never put into the downloading phase')
        # The very first sample can land before the host has said how large the file is — that is the
        # "no total yet" state, which the bar is allowed to be in. The size pair must show up as soon
        # as a total arrives, so the assertion is on the first sample that has one.
        # 第一个采样可能落在宿主还没说出文件多大之前——那是"还没有总数"的状态，进度条允许处于其中。
        # 一旦有了总数就必须出现"已下载 / 总数"，所以断言针对第一个有总数的采样。
        sized = next((s for s in samples if ' / ' in s['size']), None)
        if sized is None:
            problems.append('no sample ever showed downloaded / total: %s'
                            % [s['size'] for s in samples])
        if not percentages and not finished:
            problems.append('the bar never showed a percentage or a finished state')
        if not finished:
            problems.append('the bar never showed a finished state')
        if not any(s['speed'] for s in samples):
            # A 54 KB asset over a proxy can finish inside one 100 ms tick, which legitimately leaves
            # no measurement window. Reported, not failed — the speed arithmetic is covered by
            # build/verify/check-store-progress.js.
            # 54 KB 的资产走代理可能在一个 100 毫秒的采样间隔里结束，那确实没有测量窗口。这里只报告，
            # 不算失败——速度的算术由 build/verify/check-store-progress.js 覆盖。
            print('   (no speed sample: the download finished inside one tick)')

        # The way back has to be a fade too, and it has to land on a visible foot.
        # 回去那一段同样得是淡入，并且必须落在一个可见的标题行上。
        rising = [f for f in back if f[1] is not None and 0.05 < f[1] < 0.95]
        print('   back frames: %d (%d mid-fade), last foot=%s'
              % (len(back), len(rising), back[-1][1] if back else '-'))
        if not rising:
            problems.append('the foot came back in one step, not over a transition')
        if back and back[-1][1] is not None and back[-1][1] < 0.95:
            problems.append('the foot ended up still hidden: %s' % back[-1][1])

    deadline = time.time() + 90
    mine = []
    while time.time() < deadline:
        mine = [name for name in plugin_jars() if name.lower().startswith('sounddeviceselector')]
        if mine:
            break
        time.sleep(0.5)
    print('   installed: %s' % mine)
    if len(mine) != 1:
        problems.append('the store install produced %s' % mine)
    elif not mine[0].lower().endswith('-1.1.2.jar'):
        problems.append('the installed jar is not the release build: %s' % mine[0])

    # 2. the card must now be "installed + up to date": one button, and it says remove. The cloud tag
    # is v1.1.2 and the local descriptor says 1.1.2, so there is nothing to update to — an "update"
    # button here would be offering to download the version that is already on disk.
    # 卡片现在必须是"已安装且已是最新"：一个按钮，写着删除。云端标签是 v1.1.2、本地描述符是 1.1.2，
    # 所以没有可更新的东西——这里出现"更新"按钮，等于主动请人下载一个已经在磁盘上的版本。
    try:
        cards_now = wait_for(ws, lambda rows: first_buttons(rows) == [remove_label],
                             'the card to read installed and current', timeout=25)
        print('   after install, buttons: %s, local: %s'
              % (cards_now[0].get('buttons'), cards_now[0].get('local')))
    except SystemExit:
        problems.append('the card did not become "remove only" after a successful install: %s'
                        % [row.get('buttons') for row in read_cards(ws)])
    shown = read_cards(ws)
    local_text = shown[0].get('local') if shown else ''
    if '1.1.2' not in str(local_text or ''):
        problems.append('the card does not say which version is installed locally: %r' % local_text)
    leftover = ev(ws, """(() => {
      const card = document.querySelector('.view.is-active .scard');
      const box = card && card.querySelector('.scard__progress');
      const foot = card && card.querySelector('.scard__foot');
      return JSON.stringify({
        bar: !!box,
        footOpacity: foot ? getComputedStyle(foot).opacity : '',
        phase: card ? (card.dataset.phase || '') : 'none'
      });
    })()""", id_=63)
    leftover = json.loads(leftover) if isinstance(leftover, str) else leftover
    print('   after install, card state: %s' % leftover)
    if leftover.get('bar'):
        problems.append('the progress bar stayed after the install finished')
    if leftover.get('footOpacity') != '1':
        problems.append('the author line and button did not come back: opacity %s'
                        % leftover.get('footOpacity'))
    # 3. a local build that is ahead of the cloud must not be offered an update — and "ahead" is the
    # one case where text comparison answers backwards: `1.1.10` sorts below `1.1.2` as a string, so a
    # card driven by string ordering would offer to "update" down to v1.1.2 here.
    # 本地比云端新时不能出现更新——而"更新"恰好是文本比较会答反的那一种：`1.1.10` 按字符串排在
    # `1.1.2` 下面，所以一个按字符串排序驱动的卡片，会在这里请人"更新"到更旧的 v1.1.2。
    set_local_version('sound-device', '1.1.10')
    open_store(ws)
    try:
        wait_for(ws, lambda rows: first_buttons(rows) == [remove_label],
                 'a local build ahead of the cloud to offer nothing but remove', timeout=30)
        print('   local ahead (1.1.10 vs v1.1.2), buttons: %s' % read_cards(ws)[0].get('buttons'))
    except SystemExit:
        problems.append('a local build ahead of the cloud was offered an update: %s'
                        % [row.get('buttons') for row in read_cards(ws)])

    # 4. make the cloud genuinely ahead, without publishing anything: the installed descriptor is
    # rewritten to 1.1.1, so the store's "is there a newer one" question has a real answer. This is
    # also the interesting half of the comparison — 1.1.1 vs v1.1.2 differ by a prefix and a digit.
    # 让云端确实领先，而不发布任何东西：把已安装的描述符改成 1.1.1，于是商店那句"有没有更新的"有了
    # 真实答案。这也是比较里更有意思的那一半——1.1.1 与 v1.1.2 差一个前缀、差一个数字。
    set_local_version('sound-device', '1.1.1')
    open_store(ws)
    cards_now = wait_for(
        ws,
        lambda rows: first_buttons(rows) == [remove_label, update_label],
        'the card to offer remove and update',
    )
    print('   cloud ahead, buttons: %s, local: %s'
          % (cards_now[0].get('buttons'), cards_now[0].get('local')))
    if cards_now[0].get('buttons') != [remove_label, update_label]:
        problems.append('the update button is missing or on the wrong side: %s'
                        % cards_now[0].get('buttons'))
    shot = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=69)
    with open(os.path.join(SHOTS, 'store-update-%s.png' % language), 'wb') as fh:
        fh.write(base64.b64decode(shot['result']['data']))

    # 5. update: the same download path, replacing the jar in place
    ev(ws, "document.querySelectorAll('.scard')[0].querySelector('.scard__update').click(); 'ok'", id_=70)
    try:
        cards_now = wait_for(ws, lambda rows: first_buttons(rows) == [remove_label],
                             'the update to finish and the card to settle', timeout=120)
        print('   after update, buttons: %s, local: %s'
              % (cards_now[0].get('buttons'), cards_now[0].get('local')))
    except SystemExit:
        problems.append('the card did not settle to "remove only" after the update: %s'
                        % [row.get('buttons') for row in read_cards(ws)])
    mine = [name for name in plugin_jars() if name.lower().startswith('sounddeviceselector')]
    print('   after update, jar(s): %s' % mine)
    # One jar, and it is the new one: an update that left the old build beside the new would be two
    # plugins with one entry class, which is the state `replace_jars` exists to prevent.
    # 一个 jar，而且是新的那个：一次把旧构建留在新构建旁边的更新，等于一个入口类两个插件，
    # 而 `replace_jars` 存在的意义就是不让它发生。
    if len(mine) != 1:
        problems.append('the update left %s' % mine)
    elif not mine[0].lower().endswith('-1.1.2.jar'):
        problems.append('the update did not replace the jar with the release build: %s' % mine[0])

    # 6. remove from the card, through the modal — the same act the plugins page performs, so the same
    # confirmation, and the card has to fall back to "install" once it lands.
    # 从卡片上删，走弹窗——与插件页同一件事、同一个确认；删完之后卡片必须回到"安装"。
    probe = ev(ws, """(() => {
      const card = document.querySelectorAll('.scard')[0];
      const b = card && card.querySelector('.scard__remove');
      return JSON.stringify({ found: !!b, disabled: b ? b.disabled : null, phase: card ? (card.dataset.phase || '') : '' });
    })()""", id_=74)
    print('   remove button before click: %s' % probe)
    ev(ws, "document.querySelectorAll('.scard')[0].querySelector('.scard__remove').click(); 'ok'", id_=71)
    time.sleep(0.6)
    asked = ev(ws, "document.getElementById('confirmOk').textContent", id_=72)
    print('   modal confirm: %s' % asked)
    if not asked or asked.strip() == '':
        problems.append('pressing remove did not ask first')
    ev(ws, "document.getElementById('confirmOk').click(); 'ok'", id_=73)
    try:
        cards_now = wait_for(ws, lambda rows: first_buttons(rows) == [install_label],
                             'the card to fall back to install', timeout=30)
        print('   after remove, buttons: %s' % cards_now[0].get('buttons'))
    except SystemExit:
        problems.append('the card did not fall back to install after a remove: %s'
                        % [row.get('buttons') for row in read_cards(ws)])
    leftovers = [name for name in plugin_jars() if name.lower().startswith('sounddeviceselector')]
    if leftovers:
        problems.append('the jar survived the uninstall: %s' % leftovers)

    # 7. and the fresh-read of the plugin list is still what drives all of this: reopening the store
    # must not resurrect the installed state.
    # 而驱动这一切的仍然是"重读插件列表"：重新打开商店不能把已安装状态复活。
    open_store(ws)
    cards = wait_for(ws, lambda rows: len(rows) == 3, 'the store to come back')
    same = cards[0].get('buttons')
    print('   after reopen, buttons: %s' % same)
    if same != [install_label]:
        problems.append('an uninstalled plugin still reads %r' % same)

    # 4. a row added to the file shows up on the next open, with no restart
    CATALOGUE['plugins'].append(LATE_ROW)
    open_store(ws)
    # Four cards proves the file was re-read; the tag proves the version pass ran for the new row too.
    # 四张卡证明文件被重读了；那个 tag 证明版本那一轮也覆盖到了新行。
    cards = wait_for(
        ws,
        lambda rows: len(rows) == 4 and any(
            row['name'] == 'Published While You Watched' and row['version'] == 'v0.1' for row in rows),
        'the catalogue to be re-read',
    )
    late = {row['name']: row for row in cards}.get('Published While You Watched')
    print('   after refresh, cards: %d, late row: %s' % (len(cards), bool(late)))
    if not late:
        problems.append('a row added to the catalogue did not appear on the next open')
    elif late.get('version') != 'v0.1':
        problems.append('the late row resolved to %r' % late.get('version'))

    # 8. the launcher-version gate. Two rows, one the launcher clears by a mile and one it cannot
    # reach. The requirement is absolute: the second card must hold no button at all, and say which
    # version it wants — a disabled button would leave people pressing it and wondering.
    # 启动器版本门槛。两行：一行远远满足，一行够不着。要求是绝对的：第二张卡片里不能有任何按钮，并且
    # 要说出它想要哪个版本——一个禁用的按钮会让人一直去按，然后纳闷。
    CATALOGUE['plugins'].append(GATE_ROW_OK)
    CATALOGUE['plugins'].append(GATE_ROW_TOO_NEW)
    open_store(ws)
    cards = wait_for(ws, lambda rows: len(rows) == 6, 'the two gate rows to appear')
    by_name = {row['name']: row for row in cards}
    cleared = by_name.get('Runs On Anything') or {}
    blocked = by_name.get('Needs A Newer Launcher') or {}
    print('   gate, cleared: buttons=%s anyButton=%s' % (cleared.get('buttons'), cleared.get('anyButton')))
    print('   gate, blocked: buttons=%s anyButton=%s requires=%r'
          % (blocked.get('buttons'), blocked.get('anyButton'), blocked.get('requires')))
    if cleared.get('buttons') != [install_label]:
        problems.append('a plugin whose launcher requirement is met lost its install button: %s'
                        % cleared.get('buttons'))
    if blocked.get('anyButton'):
        problems.append('a plugin needing a newer launcher still has a button in its card')
    if blocked.get('buttons'):
        problems.append('a plugin needing a newer launcher still has buttons: %s' % blocked.get('buttons'))
    wants = blocked.get('requires') or ''
    if '99.0.0' not in wants:
        problems.append('the requirement sentence does not name the version: %r' % wants)
    elif language != 'en' and not wants.startswith('当前启动器版本过低'):
        problems.append('the requirement sentence does not read as expected: %r' % wants)
    shot = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=75)
    with open(os.path.join(SHOTS, 'store-gate-%s.png' % language), 'wb') as fh:
        fh.write(base64.b64decode(shot['result']['data']))
    return problems


def main():
    for port in (PORT, STORE_PORT):
        with socket.socket() as probe:
            if probe.connect_ex(('127.0.0.1', port)) == 0:
                raise SystemExit('port %d is already in use — something else is listening' % port)
    serve(STORE_PORT)
    problems = []
    problems += run_once('zh-CN', True, cycle=True)
    problems += run_once('en', False)
    print()
    if problems:
        for problem in problems:
            print('FAILED  ' + problem)
        sys.exit(1)
    print('OK: catalogue, language, live versions, install/uninstall state and refresh-on-open')


if __name__ == '__main__':
    main()
