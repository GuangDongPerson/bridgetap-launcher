"""Builds bridgetap-replays-<version>.jar and drops it into the launcher's vendor folder.

    python plugins/bridgetap-replays/build.py [--java-home <JDK 9+>] [--no-vendor]

The BridgeTap agent jar in Xelun-Launcher-Rust/vendor/launcher is the compile-time classpath
(Hook, chat router API); none of its classes are copied into this jar - at runtime they come from
the bridgetap plugin, which the descriptor lists as required.
"""
import argparse
import glob
import json
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile
import importlib.util

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
VENDOR = os.path.join(ROOT, "Xelun-Launcher-Rust", "vendor", "launcher")


def find_javac(java_home):
    candidates = []
    if java_home:
        candidates.append(java_home)
    if os.environ.get("JAVA_HOME"):
        candidates.append(os.environ["JAVA_HOME"])
    candidates += sorted(glob.glob(os.path.expanduser("~/.gradle/jdks/*")), reverse=True)
    exe = "javac.exe" if os.name == "nt" else "javac"
    for home in candidates:
        path = os.path.join(home, "bin", exe)
        if os.path.isfile(path):
            return path
    found = shutil.which("javac")
    if found:
        return found
    sys.exit("javac not found: pass --java-home <JDK 9 or newer>")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--java-home")
    parser.add_argument("--build-dir", help="directory for classes and jar (use a drive with free space)")
    parser.add_argument("--no-vendor", action="store_true", help="do not copy the jar into vendor/launcher")
    parser.add_argument("--native-dll", help="prebuilt x64 renderer helper (otherwise built with MSVC)")
    args = parser.parse_args()

    with open(os.path.join(HERE, "resources", "plugin.json"), encoding="utf-8") as f:
        descriptor = json.load(f)
    version = descriptor["version"]

    agents = sorted(glob.glob(os.path.join(VENDOR, "bridgetap-agent-*.jar")))
    if not agents:
        sys.exit("no bridgetap-agent-*.jar in " + VENDOR)
    classpath = agents[-1]

    sources = sorted(glob.glob(os.path.join(HERE, "src", "**", "*.java"), recursive=True))
    out = os.path.abspath(args.build_dir) if args.build_dir else os.path.join(HERE, "build")
    classes = os.path.join(out, "classes")
    shutil.rmtree(classes, ignore_errors=True)
    os.makedirs(classes)

    javac = find_javac(args.java_home)
    if args.native_dll:
        native_dll = args.native_dll
    else:
        spec = importlib.util.spec_from_file_location("renderer_native_build", os.path.join(HERE, "native", "build.py"))
        native_build = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(native_build)
        java_home = os.path.dirname(os.path.dirname(javac))
        native_dll = native_build.build(java_home, os.path.join(out, "native"))
    subprocess.check_call([javac, "--release", "8", "-encoding", "UTF-8", "-Xlint:-options",
                           "-cp", classpath, "-d", classes] + sources)

    manifest = (
        "Manifest-Version: 1.0\r\n"
        "Premain-Class: com.bridger.replays.Plugin\r\n"
        "Agent-Class: com.bridger.replays.Plugin\r\n"
        "Implementation-Title: BridgeTap Replays\r\n"
        "Implementation-Version: " + version + "\r\n\r\n"
    )
    jar = os.path.join(out, "bridgetap-replays-" + version + ".jar")
    fd, temp = tempfile.mkstemp(suffix=".jar", dir=out)
    os.close(fd)
    with zipfile.ZipFile(temp, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("META-INF/MANIFEST.MF", manifest)
        z.write(native_dll, "native/windows-x86_64/render-hooks.dll")
        for base, _, files in os.walk(classes):
            for name in sorted(files):
                full = os.path.join(base, name)
                z.write(full, os.path.relpath(full, classes).replace(os.sep, "/"))
        resources = os.path.join(HERE, "resources")
        for base, _, files in os.walk(resources):
            for name in sorted(files):
                full = os.path.join(base, name)
                z.write(full, os.path.relpath(full, resources).replace(os.sep, "/"))
        license_file = os.path.join(ROOT, "LICENSE")
        if os.path.isfile(license_file):
            z.write(license_file, "META-INF/LICENSE")
    os.replace(temp, jar)
    print("built", jar)

    if not args.no_vendor:
        for old in glob.glob(os.path.join(VENDOR, "bridgetap-replays-*.jar")):
            os.remove(old)
        shutil.copy2(jar, VENDOR)
        print("copied to", VENDOR)


if __name__ == "__main__":
    main()
