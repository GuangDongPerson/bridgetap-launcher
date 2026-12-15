"""Merge the PR's new i18n keys into the branch's language packs, preserving local key order.

The PR's packs were written as a flat key map; the local ones are flat too, but they carry keys the
PR does not (hudFontSource, uninstall.adminNote) and a different default locale. So the merge is
"append what is missing, touch nothing that exists", with an explicit list of keys whose local value
must win because the wording describes local behaviour.
"""
import io
import json
import sys

BRANCH = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\branches\replays-2.4.0-test.1\Xelun-Launcher-Rust'
PR = r'C:\tmp\bt-pull\head\Xelun-Launcher-Rust'

# Keys the branch takes from the PR verbatim.
TAKE = ('media.', 'tab.replays', 'tab.islands', 'view.replays.headline', 'view.islands.headline')

# Keys that already exist locally and must not be overwritten even though they match a prefix.
KEEP_LOCAL = {
    'media.error', 'media.imported', 'media.importedOk', 'media.jumps', 'media.noMatch',
    'media.protect', 'media.rotation', 'media.search', 'media.sent', 'media.unprotect',
}

# The PR shipped five keys in `en` only; these are the Chinese half, written to match the wording of
# the neighbouring keys rather than translated word for word.
ZH_EXTRA = {
    'media.share': '在线分享',
    'media.shareHint': '把这个回放发布到网页播放器，得到一个公开分享链接',
    'media.sharing': '上传中…',
    'media.shared': '已发布！分享链接已复制。',
    'media.sharedOpen': '已发布！请从浏览器复制分享链接。',
}


def wanted(key):
    return any(key == t or key.startswith(t) for t in TAKE)


def merge(locale, extra):
    branch_path = BRANCH + r'\assets\i18n\%s.json' % locale
    pr_path = PR + r'\assets\i18n\%s.json' % locale
    local = json.load(io.open(branch_path, encoding='utf-8'))
    pr = json.load(io.open(pr_path, encoding='utf-8'))

    added = []
    for key, value in pr.items():
        if not wanted(key) or key in local or key in KEEP_LOCAL:
            continue
        local[key] = value
        added.append(key)

    for key, value in extra.items():
        if key not in local:
            local[key] = value
            added.append(key)

    with io.open(branch_path, 'w', encoding='utf-8', newline='\n') as fh:
        json.dump(local, fh, ensure_ascii=False, indent=2)
        fh.write('\n')
    print(locale, 'added', len(added))
    for key in added:
        print('   ', key, '=', local[key])


merge('en', {})
merge('zh-CN', ZH_EXTRA)
