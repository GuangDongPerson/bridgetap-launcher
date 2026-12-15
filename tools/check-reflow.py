"""Measures the reflow that follows a deletion.

A screenshot cannot tell a 260ms slide from a jump, so this samples every card's position once per
animation frame across the whole delete → confirm → reflow sequence, then checks:

  1. the cards that survived actually moved (the reflow happened at all);
  2. they got there over many frames, not in one;
  3. they ended up exactly where the grid puts them, with the deleted card's slot filled by its
     neighbour — the ordering is `data-file`, so the check is "the third card is now the one that used
     to be fourth";
  4. deleting the last card leaves nothing behind to slide;
  5. two deletions in quick succession both land, and the second slide starts from where the cards
     were on screen rather than from where the first slide was heading;
  6. a first paint has no inline transform on any card.

Run: python branches/replays-2.4.0-test.1/tools/check-reflow.py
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
PORT = 9521
PROFILE = r'C:\tmp\bt-reflow'
OUT = r'C:\tmp\bt-reflow-shots'

# Cards in grid order, as the renderer sees them.
LAYOUT = """(() => {
  const view = document.querySelector('.view.is-active');
  const cards = view ? Array.from(view.querySelectorAll('.media__card')) : [];
  return JSON.stringify(cards.map((c) => {
    const r = c.getBoundingClientRect();
    const t = getComputedStyle(c).transform;
    return {
      file: c.dataset.file || '',
      x: Math.round(r.left * 10) / 10,
      y: Math.round(r.top * 10) / 10,
      transform: t === 'none' ? '' : t,
      inline: c.style.transform || '',
      transition: c.style.transition || ''
    };
  }));
})()"""

# One row per animation frame: [ms, [[file, x, y], ...]]
SAMPLE = """(async (ms) => {
  const view = document.querySelector('.view.is-active');
  const out = [];
  const t0 = performance.now();
  await new Promise((done) => {
    function step() {
      const now = performance.now() - t0;
      const cards = view ? Array.from(view.querySelectorAll('.media__card')) : [];
      out.push([Math.round(now), cards.map((c) => {
        const r = c.getBoundingClientRect();
        return [c.dataset.file, Math.round(r.left), Math.round(r.top)];
      })]);
      if (now < ms) requestAnimationFrame(step);
      else done();
    }
    requestAnimationFrame(step);
  });
  return JSON.stringify(out);
})"""


def write_replay(path, jumps, seconds):
    import zipfile
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('metadata.properties',
                   'status=SUCCESS\ntime=%.2f\njumps=%d\nserver=9wmc.xyz\n'
                   'created=1765400000000\nprotected=false\nformat=1\n' % (seconds, jumps))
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


def delete_card(ws, index):
    """Clicks Delete on card `index`, confirms, and samples every frame while the grid reflows."""
    script = """(async () => {
      const view = document.querySelector('.view.is-active');
      const cards = Array.from(view.querySelectorAll('.media__card'));
      const card = cards[%d];
      if (!card) return JSON.stringify({error: 'no card at %d'});
      const file = card.dataset.file;
      card.querySelector('.ghost--danger').click();
      // Wait for the dialog to be genuinely open rather than for a fixed delay. A dialog still fading
      // out from the previous answer is visible but carries `hidden`, and its button would resolve a
      // promise nobody is waiting on.
      const ok = document.getElementById('confirmOk');
      const modal = document.getElementById('confirmModal');
      const deadline = performance.now() + 1200;
      let ready = false;
      while (performance.now() < deadline) {
        if (ok && modal && !modal.hidden && modal.classList.contains('is-open')) { ready = true; break; }
        await new Promise((r) => setTimeout(r, 25));
      }
      if (!ready) return JSON.stringify({error: 'dialog never opened'});
      ok.click();
      return JSON.stringify({deleted: file});
    })()""" % (index, index)
    result = json.loads(ev(ws, script, id_=30) or '{}')
    return result


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    os.makedirs(OUT, exist_ok=True)
    data = os.path.join(PROFILE, 'localappdata', 'Xelun', 'plugin', 'bridgetap-replays', 'data')
    replays = os.path.join(data, 'replays')
    os.makedirs(replays, exist_ok=True)
    # Nine cards, three columns: three rows. Named so the grid order is obvious in the output.
    for i in range(1, 10):
        write_replay(os.path.join(replays, 'Card %d.btreplay' % i), i, 0.20 * i)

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

        ws = websocket.create_connection(ws_url, timeout=60)
        cdp(ws, 'Page.enable', id_=1)
        time.sleep(1.8)
        cdp(ws, 'Emulation.setDeviceMetricsOverride',
            {'width': 1080, 'height': 760, 'deviceScaleFactor': 1, 'mobile': False}, id_=2)
        ev(ws, "document.querySelector('.segmented__item[data-view=\"replays\"]').click(); 'ok'", id_=11)
        time.sleep(1.2)

        # ---------------------------------------------------------- 6. first paint is silent
        first = json.loads(ev(ws, LAYOUT, id_=12))
        print('first paint: %d cards' % len(first))
        for card in first:
            if card['inline']:
                problems.append('first paint left an inline transform on %s: %s'
                                % (card['file'], card['inline']))
        if len(first) < 9:
            problems.append('expected 9 cards, got %d' % len(first))

        order_before = [card['file'] for card in first]
        print('  order:', ', '.join(order_before[:6]), '…')

        # ---------------------------------------------------------- delete the third card
        # Sample in the page while the delete lands: the rAF loop has to be running before the IPC
        # round trip, or the first frames of the slide are already gone.
        ev(ws, "window.__reflowSample = []; (() => {"
               "  const view = document.querySelector('.view.is-active');"
               "  const t0 = performance.now();"
               "  function step() {"
               "    const cards = Array.from(view.querySelectorAll('.media__card'));"
               "    window.__reflowSample.push([Math.round(performance.now() - t0), cards.map((c) => {"
               "      const r = c.getBoundingClientRect();"
               "      return [c.dataset.file, Math.round(r.left), Math.round(r.top)];"
               "    })]);"
               "    if (performance.now() - t0 < 1200) requestAnimationFrame(step);"
               "  }"
               "  requestAnimationFrame(step);"
               "  return 'sampling';"
               "})()", id_=13)
        deleted = delete_card(ws, 2)
        print('\ndeleted:', deleted.get('deleted'), deleted.get('error') or '')
        time.sleep(1.5)
        sample = json.loads(ev(ws, "JSON.stringify(window.__reflowSample)", id_=14) or '[]')

        # Frames where at least one card changed position.
        moves = []
        for i in range(1, len(sample)):
            prev = {f: (x, y) for f, x, y in sample[i - 1][1]}
            cur = {f: (x, y) for f, x, y in sample[i][1]}
            changed = [f for f in cur if f in prev and prev[f] != cur[f]]
            if changed:
                moves.append((sample[i][0], changed, cur))
        print('  moving frames: %d' % len(moves))
        if len(moves) < 4:
            problems.append('reflow was a jump: only %d frames with movement' % len(moves))
        if moves:
            print('  first moving frame: %d ms, last: %d ms' % (moves[0][0], moves[-1][0]))
            span = moves[-1][0] - moves[0][0]
            if span < 120:
                problems.append('reflow finished in %d ms - too fast to be a slide' % span)

        after = json.loads(ev(ws, LAYOUT, id_=15))
        order_after = [card['file'] for card in after]
        print('  after:', ', '.join(order_after[:6]), '…')
        if len(after) != 8:
            problems.append('expected 8 cards after deleting one, got %d' % len(after))
        expected = [f for f in order_before if f != deleted.get('deleted')]
        if order_after != expected:
            problems.append('order changed in an unexpected way\n     got  %s\n     want %s'
                            % (order_after, expected))
        # The card that used to be fourth now sits where the third was.
        if len(after) >= 3 and after[2]['x'] == first[2]['x'] and after[2]['y'] == first[2]['y']:
            print('  slot 3 is now occupied by:', after[2]['file'])
        else:
            problems.append('the third slot was not refilled at the same coordinates')
        # No card may be left with an inline transform once it is over.
        for card in after:
            if card['inline']:
                problems.append('inline transform survived the reflow on %s: %s'
                                % (card['file'], card['inline']))

        # ---------------------------------------------------------- delete the last card
        print('\ndeleting the last card')
        last_index = len(after) - 1
        deleted2 = delete_card(ws, last_index)
        time.sleep(1.2)
        end = json.loads(ev(ws, LAYOUT, id_=16))
        print('  cards now: %d (deleted %s)' % (len(end), deleted2.get('deleted')))
        if len(end) != 7:
            problems.append('deleting the last card left %d cards, expected 7' % len(end))
        for card in end:
            if card['inline']:
                problems.append('inline transform survived the last-card delete on %s' % card['file'])

        # ---------------------------------------------------------- two deletions back to back
        print('\ntwo deletions in quick succession')
        ev(ws, "window.__reflowSample = []; (() => {"
               "  const view = document.querySelector('.view.is-active');"
               "  const t0 = performance.now();"
               "  function step() {"
               "    const cards = Array.from(view.querySelectorAll('.media__card'));"
               "    window.__reflowSample.push([Math.round(performance.now() - t0), cards.map((c) => {"
               "      const r = c.getBoundingClientRect();"
               "      return [c.dataset.file, Math.round(r.left), Math.round(r.top)];"
               "    })]);"
               "    if (performance.now() - t0 < 2000) requestAnimationFrame(step);"
               "  }"
               "  requestAnimationFrame(step);"
               "  return 'sampling';"
               "})()", id_=17)
        first_delete = delete_card(ws, 0)
        time.sleep(0.06)          # well inside the first 260ms slide
        second_delete = delete_card(ws, 0)
        print('  deleted %s then %s' % (first_delete.get('deleted'), second_delete.get('deleted')))
        time.sleep(2.2)
        pairs = json.loads(ev(ws, "JSON.stringify(window.__reflowSample)", id_=18) or '[]')
        final = json.loads(ev(ws, LAYOUT, id_=19))
        print('  cards now: %d' % len(final))
        if len(final) != 5:
            problems.append('two deletions left %d cards, expected 5' % len(final))
        # Every card must sit on the grid: same y for a row, same x per column, no overlaps.
        slots = {(card['x'], card['y']) for card in final}
        if len(slots) != len(final):
            problems.append('two cards share a grid slot after the reflows - they overlapped')
        # And no card may have been left mid-slide.
        for card in final:
            if card['inline']:
                problems.append('inline transform survived the double delete on %s' % card['file'])
        heights = {card['y'] for card in final}
        print('  distinct row offsets: %s' % sorted(heights))

        # ---------------------------------------------------------- second slide starts on screen
        # During the double delete, the cards that moved must never jump backwards past where they
        # already were: a slide that restarts from the first delete's *target* would show as a card
        # snapping forward and then sliding back.
        if pairs:
            per_file = {}
            for _, cards in pairs:
                for file, x, y in cards:
                    per_file.setdefault(file, []).append((x, y))
            regressions = 0
            for file, positions in per_file.items():
                for a, b in zip(positions, positions[1:]):
                    # Moving left/up only, in a grid that only ever compacts. A jump of more than half
                    # a card in the wrong direction is a restart from the wrong origin.
                    if b[1] < a[1] - 120 or b[0] < a[0] - 120:
                        regressions += 1
            if regressions:
                problems.append('%d backwards jumps during the double delete' % regressions)
            print('  per-card position samples: %d files' % len(per_file))

        # ---------------------------------------------------------- a new card does not fly in
        print('\nadding a card (picked up by the 4s poll)')
        write_replay(os.path.join(replays, 'Card 10.btreplay'), 10, 2.0)
        time.sleep(5.0)
        added = json.loads(ev(ws, LAYOUT, id_=25))
        by_file = {card['file']: card for card in added}
        print('  cards now: %d' % len(added))
        if len(added) != len(final) + 1:
            problems.append('the new card did not appear: %d cards, expected %d'
                            % (len(added), len(final) + 1))
        newcomer = by_file.get('Card 10.btreplay')
        if not newcomer:
            problems.append('the new card is missing from the grid')
        elif newcomer['inline']:
            # It has no "before" rectangle, so it must be placed, not slid in from wherever.
            problems.append('the new card arrived with a transform: %s' % newcomer['inline'])
        # And nothing may be left mid-slide once the poll has settled.
        for card in added:
            if card['inline']:
                problems.append('inline transform survived the insert on %s' % card['file'])
        slots_after = {(card['x'], card['y']) for card in added}
        if len(slots_after) != len(added):
            problems.append('two cards share a slot after the insert')

        data = cdp(ws, 'Page.captureScreenshot', {'format': 'png'}, id_=20)
        with open(os.path.join(OUT, 'after.png'), 'wb') as fh:
            fh.write(base64.b64decode(data['result']['data']))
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
    print('OK: deletion reflows slide, land on the grid, and stay quiet on first paint')


if __name__ == '__main__':
    main()
