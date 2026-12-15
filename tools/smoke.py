"""Smoke-test the built launcher over CDP with an isolated profile.

Reads the DOM instead of taking a screenshot: a screenshot lies about timing (old frame, fade-in,
z-order), while `Runtime.evaluate` reads what the page actually contains after the paint settled.
"""
import json
import os
import shutil
import subprocess
import sys
import time
import urllib.request

import websocket

EXE = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1\Xelun-Launcher-Rust\dist\Xelun-Launcher-2.4.0-test.1\Xelun.exe'
PORT = 9431
PROFILE = r'C:\tmp\bt-smoke'


class Page:
    def __init__(self, url):
        self.ws = websocket.create_connection(url, timeout=20)
        self.id = 0

    def call(self, method, params=None):
        self.id += 1
        self.ws.send(json.dumps({'id': self.id, 'method': method, 'params': params or {}}))
        while True:
            msg = json.loads(self.ws.recv())
            if msg.get('id') == self.id:
                if 'error' in msg:
                    raise RuntimeError(msg['error'])
                return msg.get('result', {})

    def eval(self, expr):
        r = self.call('Runtime.evaluate', {
            'expression': expr,
            'returnByValue': True,
            'awaitPromise': True,
        })
        if r.get('exceptionDetails'):
            raise RuntimeError(json.dumps(r['exceptionDetails'])[:500])
        return r['result'].get('value')


def wait_target(port, seconds=40):
    deadline = time.time() + seconds
    while time.time() < deadline:
        try:
            with urllib.request.urlopen('http://127.0.0.1:%d/json/list' % port, timeout=2) as fh:
                pages = [p for p in json.load(fh) if p.get('type') == 'page']
            if pages:
                return pages[0]['webSocketDebuggerUrl']
        except Exception:
            pass
        time.sleep(0.5)
    raise SystemExit('no CDP target after %ss' % seconds)


def main():
    shutil.rmtree(PROFILE, ignore_errors=True)
    os.makedirs(os.path.join(PROFILE, 'appdata'), exist_ok=True)
    os.makedirs(os.path.join(PROFILE, 'localappdata'), exist_ok=True)
    env = dict(os.environ)
    env['APPDATA'] = os.path.join(PROFILE, 'appdata')
    env['LOCALAPPDATA'] = os.path.join(PROFILE, 'localappdata')
    env['XELUN_DEBUG_PORT'] = str(PORT)
    proc = subprocess.Popen([EXE], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        url = wait_target(PORT)
        page = Page(url)
        page.call('Runtime.enable')
        time.sleep(2.5)

        report = {}
        report['title'] = page.eval('document.title')
        report['lang'] = page.eval('document.documentElement.lang')
        report['tabs'] = page.eval("[...document.querySelectorAll('.segmented__item')].map(n=>[n.dataset.view,n.textContent,n.offsetWidth])")
        report['toolbarWidth'] = page.eval("document.querySelector('.toolbar').scrollWidth")
        report['contentWidth'] = page.eval("document.querySelector('.connect').clientWidth")
        report['tabsOverflow'] = page.eval("(()=>{const t=document.querySelector('.toolbar');return t.scrollWidth>t.clientWidth})()")

        # Switch to the replays page and read what it painted.
        page.eval("document.querySelector('[data-view=\"replays\"]').click()")
        time.sleep(1.2)
        report['replays'] = page.eval("""(()=>{
          const v = document.getElementById('viewReplays');
          return {
            active: v.classList.contains('is-active'),
            hash: location.hash,
            headline: document.getElementById('pageHeadline').textContent,
            eyebrow: document.getElementById('pageEyebrow').textContent,
            empty: (v.querySelector('.plugins__emptyTitle')||{}).textContent || '',
            chip: (v.querySelector('.media__game')||{}).textContent || '',
            buttons: [...v.querySelectorAll('button')].map(b=>b.textContent),
            footerHidden: getComputedStyle(document.querySelector('.connect__footer')).display,
            toolbarRight: getComputedStyle(document.getElementById('toolbarStats')).display,
            rawKeys: [...v.querySelectorAll('*')].map(n=>n.textContent).filter(s=>/^media\\./.test(s||'')).length
          }})()""")

        page.eval("document.querySelector('[data-view=\"islands\"]').click()")
        time.sleep(1.2)
        report['islands'] = page.eval("""(()=>{
          const v = document.getElementById('viewIslands');
          return {
            active: v.classList.contains('is-active'),
            headline: document.getElementById('pageHeadline').textContent,
            empty: (v.querySelector('.plugins__emptyTitle')||{}).textContent || '',
            buttons: [...v.querySelectorAll('button')].map(b=>b.textContent),
            rawKeys: [...v.querySelectorAll('*')].map(n=>n.textContent).filter(s=>/^media\\./.test(s||'')).length
          }})()""")

        # Language switch: must repaint in place, must not reload the document.
        page.eval("window.__marker = 'alive'")
        page.eval("document.querySelector('[data-view=\"settings\"]').click()")
        time.sleep(1.0)
        page.eval("""(()=>{
          const rows = [...document.querySelectorAll('#appSettingsBody select')];
          return rows.length})()""")
        report['beforeSwitch'] = page.eval("[window.__marker, document.getElementById('pageHeadline').textContent]")
        page.eval("""(async()=>{
          const s = document.querySelector('#appSettingsBody select[data-key="appLanguage"]')
                 || [...document.querySelectorAll('#appSettingsBody select')].find(n=>[...n.options].some(o=>o.value==='en'));
          if (!s) return 'no-language-select';
          s.value='en'; s.dispatchEvent(new Event('change',{bubbles:true}));
          return 'switched';
        })()""")
        time.sleep(1.6)
        report['afterSwitch'] = page.eval("[window.__marker, document.documentElement.lang, document.getElementById('pageHeadline').textContent]")
        report['tabsEn'] = page.eval("[...document.querySelectorAll('.segmented__item')].map(n=>[n.dataset.view,n.textContent])")
        report['tabsOverflowEn'] = page.eval("(()=>{const t=document.querySelector('.toolbar');return {scroll:t.scrollWidth, client:t.clientWidth}})()")

        print(json.dumps(report, ensure_ascii=False, indent=2))
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=8)
        except Exception:
            proc.kill()
        time.sleep(1.0)
        subprocess.run(['taskkill', '/F', '/IM', 'Xelun.exe'], capture_output=True)


if __name__ == '__main__':
    main()
