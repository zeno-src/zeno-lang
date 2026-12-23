#!/usr/bin/env python3
"""Holds the engines of Zeno to the proved core.

    python3 proofs/compare.py --seeds 0-100
    python3 proofs/compare.py --seeds 0-20 --engines run,vm,c,llvm,js
    python3 proofs/compare.py one.zeno other.zeno
    python3 proofs/compare.py --shrink one.zeno --engines c

Each program is run by `zcore`, the evaluator the proofs are about, and
by each engine. What is printed has to be the same, and so has the way
it ends: with no error, or with an error of the same kind and message.
A program outside the core is left out, and counted.

`--save DIR` keeps each program an engine answers in another way.
Build both first: `cargo build --release`, and `lake build` in proofs/.
"""
import argparse
import collections
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ZENO = os.environ.get("ZENO", str(HERE.parent / "target/release/zeno"))
ZCORE = os.environ.get("ZCORE", str(HERE / ".lake/build/bin/zcore"))
SECONDS = 20

BUILDS = {
    "c": [], "release": ["--release"], "fast": ["--fast"], "minimal": ["--minimal"],
    "firmware": ["--firmware"], "no-collector": ["--no-collector"], "owned": ["--owned"],
    "llvm": ["--llvm"], "llvm-firmware": ["--llvm", "--firmware"],
    "llvm-no-collector": ["--llvm", "--no-collector"],
}
TARGETS = {
    "js": "node {f}", "ts": "node --no-warnings {f}", "py": "python3 {f}", "php": "php {f}",
    "ruby": "ruby {f}", "lua": "lua5.4 {f} 2>/dev/null || lua {f}", "java": "java {f}",
    "go": "go build -o {f}.bin {f} >&2 && {f}.bin",
    "rust": "rustc -C opt-level=0 --edition 2021 -A warnings -o {f}.bin {f} >&2 && {f}.bin",
    "cpp": "g++ -std=c++17 -O0 -w -o {f}.bin {f} >&2 && {f}.bin",
}


def limited(command, folder, shell=False):
    try:
        done = subprocess.run(command, cwd=folder, shell=shell, capture_output=True, timeout=SECONDS,
                              stdin=subprocess.DEVNULL)
        return done.returncode, done.stdout.decode(errors="replace"), done.stderr.decode(errors="replace")
    except subprocess.TimeoutExpired:
        return "too long", "", ""


def said(errors):
    """The line of an error, without what a page of advice adds."""
    found = re.search(r"^error: (.*)$", errors, re.M)
    return found.group(1).strip() if found else errors.strip().split("\n")[0][:200]


def core(files):
    """What the core says of each file. One that takes too much memory or
    time ends `zcore`, and the files after it are given to a new one."""
    files, found = [str(f) for f in files], {}
    while files:
        line = f'ulimit -v 12000000; ulimit -s unlimited; exec timeout 120 "{ZCORE}" batch "$@"'
        done = subprocess.run(["sh", "-c", line, "zcore"] + files, capture_output=True)
        for line in done.stdout.decode(errors="replace").splitlines():
            try:
                one = json.loads(line)
            except ValueError:
                continue
            found[one["file"]] = one
        left = [f for f in files if f not in found]
        if left:
            found[left[0]] = {"file": left[0], "how": "too much", "out": "", "msg": ""}
        files = left[1:]
    return found


def engine(name, file, folder):
    """How the engine ends: ("ok"|"error"|"refused"|.., printed, said)."""
    if name in ("run", "vm"):
        status, out, errors = limited([ZENO, "run"] + (["--vm"] if name == "vm" else []) + [str(file)], folder)
        if "Nothing was run" in errors:
            return "refused", "", said(errors)
    else:
        place = folder / f"{file.stem}-{name}"
        place.mkdir(exist_ok=True)
        copy = place / "p.zeno"
        shutil.copy(file, copy)
        if name in BUILDS:
            status, out, errors = limited([ZENO, "build"] + BUILDS[name] + ["p.zeno", "-o", "p"], place)
            if status != 0:
                return "refused", "", said(errors + out)
            status, out, errors = limited(["./p"], place)
        else:
            status, out, errors = limited([ZENO, "build", "--target", name, "p.zeno"], place)
            if status != 0:
                return "refused", "", said(errors + out)
            made = [f for f in place.iterdir() if f.name != "p.zeno"]
            status, out, errors = limited(TARGETS[name].format(f=f"./{made[0].name}"), place, shell=True)
        shutil.rmtree(place, ignore_errors=True)
    if status == "too long":
        return "too long", out, ""
    if status == 0:
        return "ok", out, ""
    return ("error" if status == 1 else f"status {status}"), out, said(errors)


def kind(message):
    """A message without the names in it."""
    return re.sub(r"`[^`]*`", "`..`", message)


def differs(want, got, refused=False):
    """Why the two are not the same, or None."""
    how, out, message = got
    if how == "refused":
        return f"refused: {kind(message)}" if refused else None
    if want["how"] == "ok":
        if how != "ok":
            return f"{how}: {message}"
    elif want["how"] == "raise":
        if how != "error":
            return f"{how} for an error"
        if want["msg"] != message:
            return f"error {message!r} for {want['msg']!r}"
    elif want["how"] == "gone":
        if how != "error":
            return "goes on with a `none` that a test said is not there"
    if out != want["out"]:
        a, b = want["out"].splitlines(), out.splitlines()
        at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
        return f"line {at + 1} is {(b + ['(nothing)'])[at] if at < len(b) else '(nothing)'!r} for {a[at] if at < len(a) else '(nothing)'!r}"
    return None


def shrink(file, name, folder, refused=False):
    """Takes lines and whole blocks out for as long as the engine still
    answers in another way than the core."""
    trial = folder / "shrink.zeno"
    first = differs(core([file])[str(file)], engine(name, file, folder), refused)

    def bad(lines):
        trial.write_text("\n".join(lines) + "\n")
        want = core([trial]).get(str(trial))
        if want is None or want["how"] not in ("ok", "raise", "gone"):
            return False
        got = engine(name, trial, folder)
        why = differs(want, got, refused)
        if why is None or got[0] == "too long":
            return False
        return why == first if first and first.startswith("refused") else not why.startswith("refused")

    def pieces(lines):
        """Each line, and each line with the block it opens."""
        found = []
        for i, line in enumerate(lines):
            deep = 0
            for j in range(i, len(lines)):
                text = re.sub(r'"(\\.|[^"\\])*"', "", lines[j])
                deep += text.count("{") - text.count("}")
                if deep <= 0:
                    break
            if deep == 0:
                found.append((i, j + 1))
        return sorted(found, key=lambda p: p[0] - p[1])

    lines = file.read_text().rstrip("\n").split("\n")
    if not bad(lines):
        return None
    again = True
    while again:
        again = False
        for i, j in pieces(lines):
            for new in ([lines[:i] + lines[j:]] + ([lines[:i] + lines[i + 1:j - 1] + lines[j:]] if j - i > 2 else [])):
                if len(new) < len(lines) and bad(new):
                    lines, again = new, True
                    break
            if again:
                break
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("files", nargs="*", type=Path)
    parser.add_argument("--seeds", help="random programs, as in 0-100")
    parser.add_argument("--engines", default="run,vm,c,llvm")
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    parser.add_argument("--safe", action="store_true",
                        help="random programs in which nothing raises, for --minimal and --fast")
    parser.add_argument("--past", action="store_true",
                        help="random programs without the shapes of faults already written down")
    parser.add_argument("--bare", action="store_true",
                        help="random programs that a firmware build, or one with no collector, may take")
    parser.add_argument("--save", type=Path)
    parser.add_argument("--shrink", action="store_true")
    parser.add_argument("--refused", action="store_true",
                        help="count a program that an engine refuses as another answer")
    parser.add_argument("--quiet", action="store_true", help="the counts alone")
    given = parser.parse_args()
    folder = Path(tempfile.mkdtemp(prefix="zeno-core-"))
    names = given.engines.split(",")
    files = [f.resolve() for f in given.files]
    if given.shrink:
        for f in files:
            print(shrink(f, names[0], folder, given.refused) or f"{f}: nothing to shrink")
        shutil.rmtree(folder, ignore_errors=True)
        return 0
    if given.seeds:
        sys.path.insert(0, str(HERE))
        import generate
        a, _, b = given.seeds.partition("-")
        for seed in range(int(a), int(b or a) + 1):
            files.append(folder / f"seed{seed}.zeno")
            files[-1].write_text(generate.Program(seed, safe=given.safe, past=given.past, bare=given.bare).write())
    want = {}
    for i in range(0, len(files), 100):
        want.update(core(files[i:i + 100]))
    inside = [f for f in files if want.get(str(f), {}).get("how") in ("ok", "raise", "gone")]
    ways = collections.Counter(want.get(str(f), {"how": "no answer"})["how"] for f in files)
    print("the core: " + ", ".join(f"{n} {how}" for how, n in ways.most_common()))
    with ThreadPoolExecutor(given.jobs) as pool:
        answers = {(f, n): pool.submit(engine, n, f, folder) for f in inside for n in names}
    failed = 0
    for name in names:
        same, refused, wrong = 0, collections.Counter(), []
        for f in inside:
            got = answers[f, name].result()
            why = differs(want[str(f)], got, given.refused)
            if got[0] == "refused" and not given.refused:
                refused[kind(got[2])] += 1
            elif why is None:
                same += 1
            else:
                wrong.append((f, why))
        failed += len(wrong)
        print(f"{name}: {same} the same, {len(wrong)} not, {sum(refused.values())} refused")
        if not given.quiet:
            for why, n in refused.most_common(6):
                print(f"    refused {n}: {why[:150]}")
            for f, why in wrong:
                print(f"    {f.name}: {why[:200]}")
        if given.save:
            given.save.mkdir(parents=True, exist_ok=True)
            for f, _ in wrong:
                shutil.copy(f, given.save / f"{f.stem}-{name}.zeno")
    shutil.rmtree(folder, ignore_errors=True)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
