"""Launches an isolated vanilla Minecraft 1.8.9 (offline) for plugin testing, then attaches the
launcher's plugins to it the way inject.exe does.

    python plugins/bridgetap-replays/dev/run189.py --work <empty folder> [--java8 <javaw.exe>] [--jdk <JDK 9+ home>]

Uses the libraries of an installed vanilla 1.8.9 (%APPDATA%/.minecraft) plus any extra library
roots given with --libs, and LWJGL natives from --natives. LOCALAPPDATA is redirected into the work
folder so the plugins' files and logs never touch a real Xelun install.
"""
import argparse
import glob
import json
import os
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
VENDOR = os.path.join(ROOT, "Xelun-Launcher-Rust", "vendor", "launcher")
MC = os.path.join(os.environ.get("APPDATA", ""), ".minecraft")


def allowed(lib):
    rules = lib.get("rules")
    if not rules:
        return True
    ok = False
    for rule in rules:
        name = rule.get("os", {}).get("name")
        if name is None or name == "windows":
            ok = rule["action"] == "allow"
    return ok


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--work", required=True)
    p.add_argument("--java8", default=r"C:\Program Files\Java\jre1.8.0_491\bin\javaw.exe")
    p.add_argument("--jdk", default=None)
    p.add_argument("--libs", action="append", default=[])
    p.add_argument("--natives", required=True)
    p.add_argument("--no-attach", action="store_true")
    p.add_argument("--server", help="host:port to join directly (skips the menus)")
    p.add_argument("--missing-hooks", action="store_true", help="simulate missing vanilla HUD and placement hooks")
    p.add_argument("--native-targets", action="store_true", help="reproduce the native injector's fixed core target list")
    p.add_argument("--attach-only", type=int, help="attach to an already running client with this pid")
    a = p.parse_args()

    work = os.path.abspath(a.work)
    game = os.path.join(work, "game")
    local = os.path.join(work, "localappdata")
    os.makedirs(game, exist_ok=True)
    os.makedirs(local, exist_ok=True)

    version = json.load(open(os.path.join(MC, "versions", "1.8.9", "1.8.9.json")))
    roots = [os.path.join(MC, "libraries")] + a.libs
    cp = []
    for lib in version["libraries"]:
        art = lib.get("downloads", {}).get("artifact")
        if not art or not allowed(lib):
            continue
        for r in roots:
            path = os.path.join(r, art["path"])
            if os.path.exists(path):
                cp.append(path)
                break
        else:
            print("missing", art["path"])
    cp.append(os.path.join(MC, "versions", "1.8.9", "1.8.9.jar"))

    env = dict(os.environ, LOCALAPPDATA=local)
    if a.missing_hooks:
        env["BRIDGETAP_DEV_MISSING_HOOKS"] = "1"
    if a.native_targets:
        env["BRIDGETAP_DEV_NATIVE_TARGETS"] = "1"
    if a.attach_only:
        attach(a, work, env, a.attach_only, 0)
        return
    args = [a.java8, "-Xmx1G", "-Djava.library.path=" + a.natives, "-cp", os.pathsep.join(cp),
            "net.minecraft.client.main.Main", "--username", "BridgeDev", "--version", "1.8.9",
            "--gameDir", game, "--assetsDir", os.path.join(MC, "assets"), "--assetIndex", "1.8",
            "--accessToken", "0", "--userProperties", "{}", "--width", "1280", "--height", "720"]
    if a.server:
        host, _, port = a.server.partition(":")
        args += ["--server", host, "--port", port or "25565"]
    log = open(os.path.join(work, "game.log"), "w")
    proc = subprocess.Popen(args, cwd=game, env=env, stdout=log, stderr=subprocess.STDOUT)
    print("pid", proc.pid)
    if a.no_attach:
        return
    attach(a, work, env, proc.pid, 20)


def attach(a, work, env, pid, delay):
    jdk = a.jdk or sorted(d for d in glob.glob(os.path.expanduser("~/.gradle/jdks/*"))
                          if os.path.isfile(os.path.join(d, "bin", "javac.exe")))[-1]
    javac = os.path.join(jdk, "bin", "javac.exe")
    java = os.path.join(jdk, "bin", "java.exe")
    out = os.path.join(work, "devpayload")
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    subprocess.check_call([javac, "--release", "8", "-Xlint:-options", "-d", out, os.path.join(HERE, "DevPayload.java")])
    with open(os.path.join(out, "MANIFEST.MF"), "w") as m:
        m.write("Manifest-Version: 1.0\nAgent-Class: dev.bridgetap.DevPayload\nCan-Retransform-Classes: true\nCan-Redefine-Classes: true\n\n")
    jar = os.path.join(work, "devpayload-%d.jar" % int(time.time()))
    subprocess.check_call([os.path.join(jdk, "bin", "jar.exe"), "cfm", jar, os.path.join(out, "MANIFEST.MF"), "-C", out, "dev"])

    plugins = [sorted(glob.glob(os.path.join(VENDOR, n)))[-1] for n in
               ("bridgetap-hud-*.jar", "bridgetap-agent-*.jar", "bridgetap-chat-*.jar", "bridgetap-replays-*.jar")]
    # The agent draws its HUD (coordinates overlay) from %LOCALAPPDATA%\Xelun\inject\bridgetap-hud-*.jar,
    # where the real launcher deploys it before injecting; do the same here.
    deploy = os.path.join(env["LOCALAPPDATA"], "Xelun", "inject")
    os.makedirs(deploy, exist_ok=True)
    shutil.copy2(plugins[0], deploy)
    # wait for the title screen: the payload is injected into a running client
    time.sleep(delay)
    subprocess.check_call([java, os.path.join(HERE, "Attach.java"), str(pid), jar, ";".join(plugins)], env=env, timeout=60)


if __name__ == "__main__":
    main()
