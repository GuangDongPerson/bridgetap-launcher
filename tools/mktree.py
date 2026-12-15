import os
import shutil

root = os.getcwd()
dest = os.path.join(root, 'branches', 'replays-2.4.0-test.1')
os.makedirs(dest, exist_ok=True)


def copy_tree(src, dst, skip_dirs):
    for base, dirs, files in os.walk(src):
        dirs[:] = [d for d in dirs if d not in skip_dirs]
        rel = os.path.relpath(base, src)
        target = dst if rel == '.' else os.path.join(dst, rel)
        os.makedirs(target, exist_ok=True)
        for name in files:
            shutil.copy2(os.path.join(base, name), os.path.join(target, name))


copy_tree(os.path.join(root, 'Xelun-Launcher-Rust'),
          os.path.join(dest, 'Xelun-Launcher-Rust'),
          {'target', 'dist'})
copy_tree(os.path.join(root, 'plugins'),
          os.path.join(dest, 'plugins'),
          {'build', 'dist', 'release'})

os.makedirs(os.path.join(dest, 'build'), exist_ok=True)
shutil.copy2(os.path.join(root, 'build', 'make-dist.py'),
             os.path.join(dest, 'build', 'make-dist.py'))

for name in ('pack-source.py', 'LICENSE', 'THIRD-PARTY.md', 'CHANGELOG.md',
             'README.md', 'READMEzhcn.md', 'READMEzhtw.md', '.gitignore', '.gitattributes'):
    src = os.path.join(root, name)
    if os.path.isfile(src):
        shutil.copy2(src, os.path.join(dest, name))

if os.path.isdir(os.path.join(root, 'licenses')):
    copy_tree(os.path.join(root, 'licenses'), os.path.join(dest, 'licenses'), set())

total = 0
size = 0
for base, dirs, files in os.walk(dest):
    for name in files:
        total += 1
        size += os.path.getsize(os.path.join(base, name))
print('copied files:', total)
print('dest size MB:', round(size / 1048576, 1))
print(dest)
