"""Build the x64 JNI/JVMTI renderer helper with MSVC; all output goes to --out."""
import argparse
import glob
import os
from pathlib import Path
import subprocess


def build(java_home, out):
    out = Path(out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    program_files = os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")
    candidates = sorted(glob.glob(program_files + "/Microsoft Visual Studio/*/*/VC/Tools/MSVC/*/bin/Hostx64/x64/cl.exe"))
    if not candidates:
        raise RuntimeError("MSVC x64 compiler not found; pass --native-dll with a prebuilt renderer helper")
    compiler = Path(candidates[-1])
    vc = compiler.parents[3]
    sdk = Path(program_files) / "Windows Kits/10"
    versions = sorted(p.name for p in (sdk / "Include").iterdir() if (sdk / "Lib" / p.name / "um/x64").is_dir())
    version = versions[-1]
    env = dict(os.environ)
    env["PATH"] = str(compiler.parent) + os.pathsep + env.get("PATH", "")
    env["INCLUDE"] = os.pathsep.join(map(str, [vc / "include"] + [sdk / "Include" / version / p for p in ("ucrt", "shared", "um")]))
    env["LIB"] = os.pathsep.join(map(str, [vc / "lib/x64", sdk / "Lib" / version / "ucrt/x64", sdk / "Lib" / version / "um/x64"]))
    result = out / "render-hooks.dll"
    subprocess.check_call([str(compiler), "/nologo", "/LD", "/MT", "/O2", "/W4",
                           "/I" + str(Path(java_home) / "include"), "/I" + str(Path(java_home) / "include/win32"),
                           str(Path(__file__).with_name("render_hooks.c")), "/Fo" + str(out / "render_hooks.obj"),
                           "/Fe" + str(result), "/link", "/DYNAMICBASE", "/NXCOMPAT"], cwd=out, env=env)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--java-home", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    print(build(args.java_home, args.out))
