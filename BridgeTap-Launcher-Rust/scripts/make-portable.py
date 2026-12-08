"""Build the portable single-file launcher.

The shape is the same one the Electron build shipped: one exe, first run unpacks to
`%LOCALAPPDATA%\\BridgeTap\\app\\<version>`, later launches reuse that copy. The mechanism is
different and much smaller — the payload is a zip appended to the shell executable, followed by a
32-byte footer that says where it starts. Windows ignores bytes past the PE image, so the result is
still a normal executable.

    python scripts/make-portable.py

Inputs   target/release/bridgetap-portable.exe   (the shell, windows subsystem)
         target/release/bridgetap-launcher.exe   (the app it launches)
         vendor/launcher/*                        (injector + plugin jars)
         ~/.cargo/registry/.../WebView2Loader.dll (loader wry links against on the gnu target)
Output   dist/BridgeTap-Launcher-<version>.exe (+ .sha256)

打包便携单文件启动器。

形状与 Electron 版一致：一个 exe，首次运行解到 `%LOCALAPPDATA%\\BridgeTap\\app\\<版本>`，之后复用。
机制不同且小得多——载荷是附加在外壳可执行文件后面的一个 zip，再加 32 字节尾注说明起点。Windows 会
忽略 PE 映像之后的字节，所以结果仍是一个普通可执行文件。
"""
import hashlib
import io
import os
import struct
import zipfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..'))
MAGIC = b'BTPORT\x01\x00'
FOOTER = 32

VERSION = next(
    line.split('=')[1].strip().strip('"')
    for line in io.open(os.path.join(ROOT, 'Cargo.toml'), encoding='utf-8')
    if line.strip().startswith('version =')
)


def find_webview_loader() -> str:
    """wry links WebView2Loader.dll dynamically on the gnu target; it must sit beside the app."""
    import glob
    pattern = os.path.expanduser(
        '~/.cargo/registry/src/*/webview2-com-sys-*/x64/WebView2Loader.dll')
    hits = glob.glob(pattern)
    if not hits:
        raise SystemExit('WebView2Loader.dll not found in the cargo registry')
    return hits[0]


def collect() -> dict:
    """path-inside-payload -> absolute source path.

    `vendor/launcher` carries the injector and the plugin jars. They are copied from this crate's own
    `vendor/` folder, which is where `pack.sh` in BridgeTap-Compat stages them.
    """
    files = {
        'BridgeTap.exe': os.path.join(ROOT, 'target', 'release', 'bridgetap-launcher.exe'),
        'WebView2Loader.dll': find_webview_loader(),
    }
    vendor = os.path.join(ROOT, 'vendor', 'launcher')
    for name in sorted(os.listdir(vendor)):
        path = os.path.join(vendor, name)
        if os.path.isfile(path):
            files['vendor/launcher/' + name] = path
    # The editable language packs travel as real files, exactly like the Electron build: dropping a
    # json in there adds a language without rebuilding.
    i18n = os.path.join(ROOT, 'assets', 'i18n')
    for name in sorted(os.listdir(i18n)):
        files['i18n/' + name] = os.path.join(i18n, name)
    return files


def main() -> None:
    shell = os.path.join(ROOT, 'target', 'release', 'bridgetap-portable.exe')
    if not os.path.exists(shell):
        raise SystemExit('build the shell first: cargo build --release')
    for required in collect().values():
        if not os.path.exists(required):
            raise SystemExit('missing input: ' + required)

    payload = io.BytesIO()
    with zipfile.ZipFile(payload, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for name, path in collect().items():
            archive.write(path, name)
    blob = payload.getvalue()

    with open(shell, 'rb') as handle:
        shell_bytes = handle.read()

    offset = len(shell_bytes)
    footer = MAGIC + struct.pack('<QQ', offset, len(blob)) + b'\x00' * 8
    assert len(footer) == FOOTER

    out_dir = os.path.join(ROOT, 'dist')
    os.makedirs(out_dir, exist_ok=True)
    # The release name, not the build name. Two reasons, both measured:
    #   · The Electron 1.1.0 updater only accepts `BridgeTap-(Injector|Launcher)-*.exe`; an asset
    #     called `BridgeTap-Portable-*` is invisible to every user still on that build.
    #   · `install` in this project replaces the file the user double-clicks, and it asks the
    #     *content* whether it is a portable — so the name is free to be the release name.
    # 发布名，不是构建名。两个理由都是实测出来的：
    #   · Electron 1.1.0 的更新器只认 `BridgeTap-(Injector|Launcher)-*.exe`；叫 `BridgeTap-Portable-*`
    #     的资产对还停留在那个构建上的用户完全不可见。
    #   · 本项目 install 会替换用户双击的那个文件，而"是不是便携包"是按**内容**判断的——名字于是可以
    #     放心用发布名。
    out = os.path.join(out_dir, 'BridgeTap-Launcher-{}.exe'.format(VERSION))
    with open(out, 'wb') as handle:
        handle.write(shell_bytes)
        handle.write(blob)
        handle.write(footer)

    # The checksum is not optional in practice: the Electron updater refuses a download it cannot
    # verify (`noChecksum`), so a release without this file cannot reach the people it most needs to.
    # 校验和实际上不是可选项：Electron 更新器会拒绝一次无法校验的下载（`noChecksum`），所以缺少这个
    # 文件的发布，恰恰到不了最需要它的那批人。
    with open(out, 'rb') as handle:
        digest = hashlib.sha256(handle.read()).hexdigest()
    with io.open(out + '.sha256', 'w', encoding='utf-8', newline='\n') as handle:
        handle.write('{} *{}\n'.format(digest, os.path.basename(out)))

    print('payload : {} entries, {:.1f} KB'.format(len(collect()), len(blob) / 1024))
    print('shell   : {:.1f} KB'.format(len(shell_bytes) / 1024))
    print('output  : {} ({:.1f} MB)'.format(out, os.path.getsize(out) / 1024 / 1024))
    print('sha256  : {}'.format(digest))


if __name__ == '__main__':
    main()
