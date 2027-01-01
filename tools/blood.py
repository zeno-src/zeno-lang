#!/usr/bin/env python3
"""Hold Zeno to what docs/blood.md says of Blood.

    python3 tools/blood.py                  # the programs in tools/blood
    python3 tools/blood.py --source DIR     # and Blood's own examples, in a copy of its source
    python3 tools/blood.py --source DIR --apps   # and its three everyday programs (a few minutes)
    python3 tools/blood.py --only kinds     # only what has `kinds` in its name
    python3 tools/blood.py --write          # write down what is printed now

Blood has to be here (docs/blood.md says where Zeno looks for it), in the
version src/blood.rs names. Four things are tried:

  - Each `x.zeno` in tools/blood is run, run on the VM, and built and run.
    Each of the three prints what `x.txt` says, and ends as the others do.
  - Each `x.zeno` in tools/blood/wrong is checked, and the mistakes said
    are the ones in its `x.txt`.
  - Each `.blood` file is run, checked and tested through `zeno` and
    through `blood`, and the two print the same and end the same. Those
    are the ones in tools/blood, and with `--source` the examples that
    come with Blood.
  - With `--source`, the packages in Blood's `examples/` are tested
    through `zeno test`, and with `--apps` its everyday programs too.

`ZENO` names the `zeno` to try: `target/release/zeno` otherwise.
"""

import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HERE = ROOT / "tools" / "blood"
EXE = ".exe" if os.name == "nt" else ""
ZENO = os.environ.get("ZENO") or str(ROOT / "target" / "release" / f"zeno{EXE}")
VERSION = re.search(r'VERSION: &str = "([\d.]+)"', (ROOT / "src" / "blood.rs").read_text(encoding="utf-8")).group(1)
LONGEST = 600


def blood():
    """Blood's compiler, as Zeno finds it."""
    home = Path.home() / ".blood"
    for program in [os.environ.get("ZENO_BLOOD"), shutil.which("blood"), home / "toolchains" / f"v{VERSION}" / f"blood{EXE}", home / "bin" / f"blood{EXE}"]:
        if program and Path(program).is_file():
            return str(program)
    sys.exit(f"blood.py: there is no Blood here. Version {VERSION} is at blood-lang.org")


def run(words, folder, longest=LONGEST):
    """What a command printed, where errors go to the same place, and how it ended."""
    options = {} if os.name == "nt" else {"start_new_session": True}
    started = subprocess.Popen([str(word) for word in words], cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.PIPE, stdin=subprocess.DEVNULL, **options)
    try:
        done = started.communicate(timeout=longest)
    except subprocess.TimeoutExpired:
        # What it started is stopped with it.
        if os.name == "nt":
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(started.pid)], capture_output=True)
        else:
            os.killpg(started.pid, signal.SIGKILL)
        started.communicate()
        return "", "it did not end", "no end"
    text = [out.decode("utf-8", "replace").replace("\r\n", "\n") for out in done]
    return text[0], text[1], started.returncode


def said(text):
    """An error without the lines that show where it is: a built program does not have them."""
    return "\n".join(line for line in text.splitlines() if line.startswith(("error", "zeno:")))


def program(name, write):
    """One program of Zeno: run, run on the VM, and built."""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        folder = Path(folder) / "blood"
        shutil.copytree(HERE, folder)
        out, err, ended = run([ZENO, "run", f"{name}.zeno"], folder)
        printed = f"{out}{said(err)}\nexit {ended}\n"
        wanted = HERE / f"{name}.txt"
        if write:
            wanted.write_text(printed, encoding="utf-8", newline="\n")
        wrong = []
        if not wanted.is_file() or wanted.read_text(encoding="utf-8") != printed:
            wrong.append(f"`zeno run` printed\n{printed}{err}")
        out, err, ended = run([ZENO, "run", "--vm", f"{name}.zeno"], folder)
        if f"{out}{said(err)}\nexit {ended}\n" != printed:
            wrong.append(f"`zeno run --vm` printed\n{out}{err}exit {ended}")
        out, err, ended = run([ZENO, "build", f"{name}.zeno", "-o", f"built{EXE}"], folder)
        if ended != 0:
            wrong.append(f"`zeno build` said\n{out}{err}")
        else:
            out, err, ended = run([folder / f"built{EXE}"], folder)
            if f"{out}{said(err)}\nexit {ended}\n" != printed:
                wrong.append(f"the program built printed\n{out}{err}exit {ended}")
        if "\ntest " in (HERE / f"{name}.zeno").read_text(encoding="utf-8"):
            for words in (["test"], ["test", "--build"]):
                out, err, ended = run([ZENO, *words, f"{name}.zeno"], folder)
                if ended != 0 or " 0 failed" not in out:
                    wrong.append(f"`zeno {' '.join(words)}` said\n{out}{err}")
        return wrong


def mistakes(name, write):
    """What `zeno check` says of a program that is wrong."""
    out, err, ended = run([ZENO, "check", f"{name}.zeno"], HERE / "wrong")
    printed = f"{out}{err}"
    wanted = HERE / "wrong" / f"{name}.txt"
    if write:
        wanted.write_text(printed, encoding="utf-8", newline="\n")
    if ended == 0:
        return ["`zeno check` found nothing wrong"]
    return [] if wanted.is_file() and wanted.read_text(encoding="utf-8") == printed else [f"`zeno check` said\n{printed}"]


def same(path, compiler):
    """A file of Blood in no package, through `zeno` and through `blood`."""
    wrong = []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        folder = Path(folder)
        shutil.copy(path, folder / path.name)
        # A server does not end by itself, and is stopped.
        longest = 8 if "server" in path.name else LONGEST
        ours, theirs = (run([tool, "run", path.name], folder, longest) for tool in (ZENO, compiler))
        if ours != theirs:
            wrong.append(f"`zeno run` gave {ours}\nand `blood run` gave {theirs}")
        # Blood checks and tests a package, so it is given one with the file.
        (folder / "one").mkdir()
        shutil.copy(path, folder / "one" / path.name)
        (folder / "one" / "package.blood").write_text('Package { name: "one_file" }\n', encoding="utf-8")
        for command in ("check", "test"):
            ours, theirs = run([ZENO, command, path.name], folder), run([compiler, command, path.name], folder / "one")
            if ours[2] != theirs[2] or count(ours[0]) != count(theirs[0]):
                wrong.append(f"`zeno {command}` gave {ours}\nand `blood {command}` gave {theirs}")
    return wrong


def count(text):
    """How many tests were passed, failed and refused, of the line that counts them."""
    return re.findall(r"(picked|passed|failed|refused)=(\d+)", text)


def package(folder):
    """The tests of a whole package of Blood."""
    out, err, ended = run([ZENO, "test", folder / "package.blood"], folder.parent)
    passed = dict(count(out)).get("passed", "0")
    return [] if ended == 0 and passed != "0" else [f"`zeno test` said\n{out[-3000:]}{err[-3000:]}"]


def main():
    words = sys.argv[1:]
    write = "--write" in words
    only = words[words.index("--only") + 1] if "--only" in words else ""
    source = Path(words[words.index("--source") + 1]).resolve() if "--source" in words else None
    compiler = blood()
    tried = [(f"{path.stem}.zeno", program, (path.stem, write)) for path in sorted(HERE.glob("*.zeno"))]
    tried += [(f"wrong/{path.stem}.zeno", mistakes, (path.stem, write)) for path in sorted((HERE / "wrong").glob("*.zeno"))]
    files = sorted(HERE.glob("*.blood"))
    apart = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
    if source:
        files += sorted((source / "skills" / "blood" / "examples").glob("*.blood"))
        for folder in sorted((source / "examples").iterdir()):
            if (folder / "package.blood").is_file() and folder.name in ("c-host", "c-library"):
                copy = Path(apart.name) / folder.name
                shutil.copytree(folder, copy)
                tried.append((f"examples/{folder.name}", package, (copy,)))
    if source and "--apps" in words:
        # In a workspace of their own, with the packages they use. Blood's
        # has its compiler too.
        apps = Path(apart.name) / "apps"
        shutil.copytree(source / "pkg", apps / "pkg")
        shutil.copytree(source / "bench" / "everyday", apps / "everyday")
        (apps / "workspace.blood").write_text('Workspace { members: ["pkg/**", "everyday/*"] }\n', encoding="utf-8")
        tried += [(f"everyday/{name}", package, (apps / "everyday" / name,)) for name in ("etl", "todobackend", "webhook-hub")]
    tried += [(path.name, same, (path, compiler)) for path in files]
    tried = [one for one in tried if only in one[0]]
    wrong = 0
    with ThreadPoolExecutor(max(1, (os.cpu_count() or 2) - 1)) as pool:
        for (name, _, _), found in zip(tried, pool.map(lambda one: one[1](*one[2]), tried)):
            print(f"{'WRONG' if found else 'ok   '} {name}", flush=True)
            for one in found:
                print("    " + one.strip().replace("\n", "\n    "), flush=True)
            wrong += bool(found)
    apart.cleanup()
    print(f"{len(tried)} tried, {wrong} wrong.")
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
