"""
Builds the clean source archive attached to a release.

The GitHub-ready archive contains only the Rust launcher sources, assets, scripts, documentation,
licenses and the checked-in compiled plugin/injector inputs needed for a standalone portable build:

    Xelun-Source-<version>/
        .gitattributes  .gitignore  CHANGELOG.md  LICENSE  THIRD-PARTY.md
        README.md  READMEzhcn.md  READMEzhtw.md  pack-source.py
        licenses/
        Xelun-Launcher-Rust/
            Cargo.toml  Cargo.lock  build.rs  .cargo/  src/  assets/  scripts/  docs/
            vendor/launcher/    <- compiled built-in plugin jars and injector

The three built-in plugin source trees live in separate repositories and are intentionally absent.
Their compiled jars, the BridgeTap HUD library and the injector travel under `vendor/launcher/`.

Build products, downloaded dependencies and machine-specific toolchains are still left out; the
launcher itself can be rebuilt from what is inside the archive.

打出可直接上传 GitHub 的启动器源码包：只包含 Rust 启动器源码、资源、脚本、文档、许可证，以及
随仓库提交的已编译插件和注入器输入。

三个内置插件（BridgeTap、Chat Commands、Replays and Islands）的源码位于其它仓库，本包不包含；
它们的编译 jar、BridgeTap 所需 HUD 运行库和注入器统一放在 `vendor/launcher/`：

    Xelun-Source-<版本>/
        .gitattributes  .gitignore  CHANGELOG.md  LICENSE  THIRD-PARTY.md
        README.md  READMEzhcn.md  READMEzhtw.md  pack-source.py
        licenses/
        Xelun-Launcher-Rust/
            Cargo.toml  Cargo.lock  build.rs  .cargo/  src/  assets/  scripts/  docs/
            vendor/launcher/    <- 内置插件编译 jar 与注入器

`vendor/launcher/` 按二进制保存，使仓库不需要外部插件工程就能直接构建便携版。

构建产物、下载来的依赖、跟本机绑定的工具链仍然不打进去：启动器本身能从包里的内容重建。
"""
import os
import zipfile

ROOT = os.path.abspath('.')

# Directories copied wholesale, minus the skip rules below.
# All three built-in plugin source trees live in separate repositories. This archive contains only
# the launcher source plus their compiled jars under `vendor/launcher/`.
# 整目录拷贝的顶层目录，跳过规则见下。
# 三个内置插件的源码都在其它仓库；本包只包含启动器源码，以及 `vendor/launcher/` 下的编译 jar。
INCLUDE_DIRS = ['Xelun-Launcher-Rust', 'licenses', 'tools']

# Single files at the repository root
# 仓库根目录下的单文件
ROOT_FILES = [
    '.gitattributes',
    '.gitignore',
    'CHANGELOG.md',
    'LICENSE',
    'README.md',
    'READMEzhcn.md',
    'READMEzhtw.md',
    'THIRD-PARTY.md',
    'pack-source.py',
]
OPTIONAL_ROOT_FILES = []

# Any path segment equal to one of these is pruned
# 路径里出现这些目录名就整枝跳过
SKIP_DIRS = {
    'node_modules', 'dist', 'dist-test', 'target', '.gradle', '.git', 'snapshots',
    '.tools', '.pack', '.workbuddy', '__pycache__', 'build',
}

# Nothing is skipped by name any more. `vendor/launcher/` used to be pruned because the plugin
# project rebuilt those jars from source; with that project out of the archive they are unreplaceable,
# so they stay.
# 不再按名字跳过任何东西。`vendor/launcher/` 以前会被剪掉，因为插件工程能从源码重打那些 jar；那个工程
# 不在包里之后它们无法重建，所以留着。
SKIP_FILES = set()

# Documentation screenshots that are actually referenced; the rest of docs/*.png is dev output
# 文档里真正引用到的截图；docs 下其余 png 属于开发过程产物
KEEP_PNG = {
    'color-light.png',
    'color-open.png',
    'icon-preview.png',
    'shot-devices.png',
    'theme-dark.png',
    'theme-light.png',
}

# Files that ride along as binaries and must be called out in the summary, because a source archive
# that contains executables should say so instead of leaving it to be discovered.
# 按二进制随包走的文件，必须在汇总里点名——一个含可执行文件的源码包应该自己说清楚，而不是让人去发现。
BINARY_NOTES = (
    'Xelun-Launcher-Rust/vendor/launcher/',
)


def keep(rel):
    if rel in SKIP_FILES:
        return False
    # MiSans cannot be redistributed; it is fetched before a build that needs the exact face
    # MiSans 不能随仓库分发，需要精确字形时在构建前取回
    if '/assets/fonts/misans/' in rel:
        return False
    if any(part in SKIP_DIRS for part in rel.split('/')):
        return False
    if '/docs/' in rel and rel.lower().endswith('.png') and os.path.basename(rel) not in KEEP_PNG:
        return False
    return True


def collect():
    entries = []
    for item in INCLUDE_DIRS:
        if not os.path.isdir(item):
            raise SystemExit('missing directory: ' + item)
        for base, dirs, files in os.walk(item):
            dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
            for name in files:
                rel = os.path.relpath(os.path.join(base, name), ROOT).replace('\\', '/')
                if keep(rel):
                    entries.append(rel)
    return sorted(entries)


def main():
    # One source of truth for the version: the crate manifest.
    # 版本只有一个来源：crate 清单。
    with open('Xelun-Launcher-Rust/Cargo.toml', encoding='utf-8') as fh:
        version = next(
            line.split('=')[1].strip().strip('"')
            for line in fh
            if line.strip().startswith('version =')
        )
    name = 'Xelun-Source-' + version
    out = name + '.zip'

    entries = collect()
    roots = [f for f in ROOT_FILES if os.path.isfile(f)]
    roots += [f for f in OPTIONAL_ROOT_FILES if os.path.isfile(f)]
    missing = [f for f in ROOT_FILES if f not in roots]
    if missing:
        raise SystemExit('missing root file(s): ' + ', '.join(missing))

    # A launcher source archive without its built-in plugins cannot produce a portable package, and
    # the failure would only show up at `make-portable.py` time. Catch it here instead.
    # 启动器源码包少了内置插件就打不出便携包，而那个失败要等到 `make-portable.py` 才暴露。在这里拦住。
    for required in ('Xelun-Launcher-Rust/vendor/launcher/',):
        if not any(rel.startswith(required) for rel in entries):
            raise SystemExit('nothing under ' + required + ' - the built-in plugins are missing')

    with zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for rel in roots:
            z.write(rel, name + '/' + rel)
        for rel in entries:
            z.write(rel, name + '/' + rel)

    binaries = [rel for rel in entries if rel.startswith(BINARY_NOTES)]
    raw = sum(os.path.getsize(f) for f in roots) + sum(os.path.getsize(e) for e in entries)
    print('version : ' + version)
    print('files   : %d (+%d at root)' % (len(entries), len(roots)))
    print('raw     : %.1f MB' % (raw / 1024 / 1024))
    print('archive : %s  %.2f MB' % (out, os.path.getsize(out) / 1024 / 1024))
    print('built-in: %d file(s) under vendor/launcher (jars + injector, packed as binaries)'
          % len(binaries))


if __name__ == '__main__':
    main()
