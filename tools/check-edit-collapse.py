"""Measures the action row collapsing in edit mode.

Four questions, all of which a screenshot answers badly:

  1. Does the row actually reach zero, and does the card lose exactly that height?
  2. Is the change animated, or does it jump? Sampled every frame for the length of the transition.
  3. Does the card keep a strip of nothing under its last line — the leftover a zero-height child's
     gap produces?
  4. Does leaving edit mode put both back?

The card is a grid item, so its height is the row height; if one card's row does not collapse, the
number in `card_h` will not move and the reason will be visible in `rows`.

Run: python branches/replays-2.4.0-test.1/tools/check-edit-collapse.py
"""
import base64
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
PORT = 9511
PROFILE = r'C:\tmp\bt-edit-collapse'
OUT = r'C:\tmp\bt-edit-collapse-shots'

READ = """(() => {
  const cs = getComputedStyle;
  const card = document.querySelector('.media__card');
  if (!card) return JSON.stringify({error: 'no card'});
  const wrap = card.querySelector('.media__actions');
  const tools = card.querySelector('.media__tools');
  const cr = card.getBoundingClientRect();
  const wr = wrap.getBoundingClientRect();
  // Last visible child inside the card: where the card's content really ends.
  let lastBottom = cr.top;
  for (const child of card.children) {
    const r = child.getBoundingClientRect();
    if (r.height > 0.5) lastBottom = Math.max(lastBottom, r.bottom);
  }
  return JSON.stringify({
    card_h: Math.round(cr.height * 10) / 10,
    wrap_h: Math.round(wr.height * 10) / 10,
    tools_h: Math.round(tools.getBoundingClientRect().height * 10) / 10,
    tools_opacity: cs(tools).opacity,
    rows: cs(wrap).gridTemplateRows,
    wrap_mb: cs(wrap).marginBottom,
    // Distance from the last real content to the card's inner bottom edge, minus its padding.
    tail: Math.round((cr.bottom - parseFloat(cs(card).paddingBottom) - lastBottom) * 10) / 10,
    editing: document.querySelector('.plugins.media').classList.contains('is-editing'),
    bar_on: document.getElementById('mediaBar')?.classList.contains('is-on') || false
  });
})()"""

# One sample per animation frame for ~400ms: enough to see whether height moves in steps or jumps.
SAMPLE = """(async () => {
  const card = document.querySelector('.media__card');
  const wrap = card.querySelector('.media__actions');
  const out = [];
  const t0 = performance.now();
  await new Promise((done) => {
    function step() {
      const now = performance.now() - t0;
      out.push([Math.round(now), Math.round(wrap.getBoundingClientRect().height * 10) / 10,
                Math.round(card.getBoundingClientRect().height * 10) / 10]);
      if (now < 400) requestAnimationFrame(step);
      else done();
    }
    requestAnimationFrame(step);
  });
  return JSON.stringify(out);
})()"""


def write_replay(path):
    import zipfile
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('metadata.properties',
                   'status=SUCCESS\ntime=6.62\njumps=7\nserver=Hypixel: Bridge\n'
                   'created=1765400000000\nprotected=false\nformat=1\n')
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


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    os.makedirs(OUT, exist_ok=True)
    replays = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays',
                           'data', 'replays')
    os.makedirs(replays, exist_ok=True)
    for name in ('Best run 6.62', 'Run 2', 'Run 3'):
        write_replay(os.path.join(replays, name + '.btreplay'))

    roaming = os.path.join(PROFILE, 'roaming')
    local = os.path.join(PROFILE, 'localappdata')
    for d in (roaming, local, os.path.join(roaming, 'Xelun'), os.path.join(local, 'Xelun')):
        os.makedirs(d, exist_ok=True)
    with open(os.path.join(roaming, 'Xelun', 'settings.json'), 'w', encoding='utf-8') as fh:
        json.dump({'onboardingDone': True, 'theme': 'dark'}, fh)

    shutil.rmtree(os.path.join(WORK, 'i18n'), ignore_errors=True)
    shutil.copytree(os.path.join(ROOT, r'Xelun-Launcher-Rust\assets\i18n'),
                    os.path.join(WORK, 'i18n'))

    env = dict(os.environ)
    env['APPDATA'] = roaming
    env['LOCALAPPDATA'] = local
    env['XELUN_DEBUG_PORT'] = str(PORT)
    proc = subprocess.Popen([EXE], cwd=WORK, env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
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
        cdp(ws, 'Emulation.setDeviceMetricsOverride',
            {'width': 1080, 'height': 700, 'deviceScaleFactor': 1, 'mobile': False}, id_=2)
        ev(ws, "document.querySelector('.segmented__item[data-view=\"replays\"]').click(); 'ok'", id_=11)
        time.sleep(1.0)

        print('--- settled, not editing ---')
        before = json.loads(ev(ws, READ, id_=12))
        print(json.dumps(before, ensure_ascii=False, indent=2))

        # Click the edit toggle and sample the transition frame by frame.
        frames = ev(ws, "(() => { const b = JSON.parse(%s); return 'x' })()" % json.dumps('null'), id_=13)
        sample = json.loads(ev(
            ws,
            "(() => { document.querySelector('.media__edit').click(); return 'clicked'; })()",
            id_=14) and ev(ws, SAMPLE, id_=15))
        print('\n--- collapse, per frame (ms, wrap_h, card_h) ---')
        step = max(1, len(sample) // 14)
        for row in sample[::step]:
            print('   %4d ms   wrap %6.1f   card %6.1f' % tuple(row))
        print('   ... last:', sample[-1])

        time.sleep(0.6)
        print('\n--- settled, editing ---')
        during = json.loads(ev(ws, READ, id_=16))
        print(json.dumps(during, ensure_ascii=False, indent=2))

        data = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=17)
        with open(os.path.join(OUT, 'editing.png'), 'wb') as fh:
            fh.write(base64.b64decode(data['result']['data']))

        # Leave edit mode and sample again.
        sample2 = json.loads(ev(
            ws,
            "(() => { document.querySelector('.media__edit').click(); return 'clicked'; })()",
            id_=18) and ev(ws, SAMPLE, id_=19))
        print('\n--- restore, per frame (ms, wrap_h, card_h) ---')
        for row in sample2[::max(1, len(sample2) // 14)]:
            print('   %4d ms   wrap %6.1f   card %6.1f' % tuple(row))
        print('   ... last:', sample2[-1])

        time.sleep(0.6)
        print('\n--- settled, back to normal ---')
        after = json.loads(ev(ws, READ, id_=20))
        print(json.dumps(after, ensure_ascii=False, indent=2))

        data = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=21)
        with open(os.path.join(OUT, 'normal.png'), 'wb') as fh:
            fh.write(base64.b64decode(data['result']['data']))

        ws.close()

        # ---------------------------------------------------------------- verdict
        problems = []
        if during['wrap_h'] > 0.5:
            problems.append('action row did not reach zero: %.1f px' % during['wrap_h'])
        if during['tools_opacity'] != '0':
            problems.append('tools opacity is %s, expected 0' % during['tools_opacity'])
        if during['card_h'] >= before['card_h'] - 20:
            problems.append('card did not shrink: %s -> %s' % (before['card_h'], during['card_h']))
        if abs(after['card_h'] - before['card_h']) > 0.6:
            problems.append('card did not return: %s -> %s' % (before['card_h'], after['card_h']))
        if abs(after['wrap_h'] - before['wrap_h']) > 0.6:
            problems.append('action row did not return: %s -> %s' % (before['wrap_h'], after['wrap_h']))
        if during['tail'] > 1.5:
            problems.append('10px-class leftover under the last line: tail=%.1f px' % during['tail'])
        # Animated, not instant: at least three distinct heights on the way down and up.
        down = {row[1] for row in sample}
        up = {row[1] for row in sample2}
        if len(down) < 4:
            problems.append('collapse was a jump, only %d distinct heights' % len(down))
        if len(up) < 4:
            problems.append('restore was a jump, only %d distinct heights' % len(up))
        # Monotonic: no bounce.
        def monotonic(rows, going_down):
            heights = [row[1] for row in rows]
            for a, b in zip(heights, heights[1:]):
                if going_down and b > a + 1.5:
                    return False
                if not going_down and b < a - 1.5:
                    return False
            return True
        if not monotonic(sample, True):
            problems.append('collapse height went back up mid-animation')
        if not monotonic(sample2, False):
            problems.append('restore height went back down mid-animation')

        print('')
        if problems:
            print('FAILED: %d problem(s)' % len(problems))
            for p in problems:
                print('  ' + p)
            raise SystemExit(1)
        print('OK: row collapses to zero, card follows, no leftover, both directions animated')
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except Exception:
            proc.kill()


if __name__ == '__main__':
    main()
