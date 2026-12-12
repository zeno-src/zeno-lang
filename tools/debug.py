#!/usr/bin/env python3
"""Show that `zeno build --debug` changes nothing but the marks, and that a
program built with it is stepped through on the emulated board.

    python3 tools/debug.py                 # both halves below
    python3 tools/debug.py builds          # every program, every way, with and without --debug
    python3 tools/debug.py board           # gdb on the emulated Cortex-M3
    python3 tools/debug.py builds --only examples/   # programs whose name has this
    python3 tools/debug.py builds --jobs 2           # how many at once (one per processor)

`zeno build --debug` puts a `#line` mark in front of each statement of
the C, and asks the C compiler for `-g -Og` (decisions chapter 67).
Nothing else is meant to change.

builds: every example and every program of tools/targets/ is built each
way a build that writes C can be asked for (WAYS below), once without
`--debug` and once with it. Both must build, or both be refused in the
same words; the two programs must print the same, say the same on the
error stream and end with the same number. And with the flag, every
`#line` that names the C file must name the line it is on. A program
that runs longer than LONGEST seconds counts as different.

board: a program of two files is built with `--board
boards/qemu-cortex-m3 --debug`, QEMU runs it stopped, with its gdb stub
open, and gdb (`gdb-multiarch` or `arm-none-eabi-gdb`) is told to stop
at a line of the `.zeno` file, go on a line, step into a function of
the program, and show a variable. It needs arm-none-eabi-gcc,
qemu-system-arm and one of the two gdbs: the workflow `board` installs
them. Where one is missing, it says which and stops with 1.

The exit code is 1 if anything differed or failed.
"""

import argparse
import importlib.util
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
ZENO = REPO / "target/release/zeno"

# The builds that write C, by the words given to `zeno build`.
WAYS = {
    "plain": [],
    "firmware": ["--firmware"],
    "no-collector": ["--no-collector"],
    "owned": ["--owned"],
    "release": ["--release"],
    "fast": ["--fast"],
    "minimal": ["--minimal"],
    "minimal-no-collector": ["--minimal", "--no-collector"],
}

LONGEST = 20

# A program that calls itself without end runs out of stack, which a C
# build with checks stops on as `zeno run` does. In a build that leaves
# out the checks (`--release` keeps the check of depth, but `-O2` turns
# such a call into a loop of its own accord) what happens depends on how
# hard the C compiler works: `-O2` loops for ever and `-Og` runs out of
# stack. Neither is what the program means, so these are left out there.
LEFT_OUT = {
    "tools/targets/edge-deep.zeno": {"release", "fast", "minimal", "minimal-no-collector"},
    "tools/targets/edge-deep-3.zeno": {"release", "fast", "minimal", "minimal-no-collector"},
}


def load_targets():
    """tools/targets.py, for its list of programs."""
    spec = importlib.util.spec_from_file_location("targets", REPO / "tools/targets.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


TARGETS = load_targets()


def build_and_run(program, words, place):
    """Build the program in a fresh copy of its folder and run what was
    built: (what `zeno build` said if it refused, what the program did,
    the C it was built from)."""
    if place.exists():
        shutil.rmtree(place)
    shutil.copytree(program.folder, place, symlinks=True)
    built = subprocess.run([str(ZENO), "build", *words, program.file], cwd=place, capture_output=True, timeout=300)
    if built.returncode != 0:
        # The words, not where the files were.
        return (built.stderr.replace(str(place).encode(), b"<folder>"), None, None)
    name = re.search(rb"Built (\S+?)\. Run it with (\S+)", built.stdout)
    if not name:
        return (b"zeno build did not say what it built: " + built.stdout, None, None)
    c = (place / (name.group(1).decode() + ".c")).read_text(errors="replace")
    command = [str(place / name.group(2).decode())] + program.args
    stdin = program.stdin.encode() if isinstance(program.stdin, str) else program.stdin
    try:
        ran = subprocess.run(command, cwd=place, input=stdin, capture_output=True, timeout=LONGEST)
        did = (ran.returncode, ran.stdout, ran.stderr.replace(str(place).encode(), b"<folder>"))
    except subprocess.TimeoutExpired:
        did = ("ran longer than %d seconds" % LONGEST, b"", b"")
    return (None, did, c)


def wrong_marks(c, c_file):
    """The marks back to the C file that do not name the line they are on."""
    wrong = []
    for at, line in enumerate(c.splitlines(), 1):
        found = re.fullmatch(r'#line (\d+) "(.*)"', line)
        if found and found.group(2) == c_file and int(found.group(1)) != at + 1:
            wrong.append(at)
    return wrong


def compare(job):
    """One program, one way, built without and with --debug. None if the
    two agree, or a line that says what differs."""
    program, way, scratch = job
    key = f"{program.name.replace('/', '_').replace('#', '_')}-{way}"
    plain = build_and_run(program, WAYS[way], scratch / "plain" / key)
    debug = build_and_run(program, WAYS[way] + ["--debug"], scratch / "debug" / key)
    shutil.rmtree(scratch / "plain" / key, ignore_errors=True)
    shutil.rmtree(scratch / "debug" / key, ignore_errors=True)
    problems = []
    if plain[0] is not None or debug[0] is not None:
        if plain[0] != debug[0]:
            problems.append("one builds and the other does not, or they are refused in other words: "
                            + (debug[0] or plain[0] or b"").decode(errors="replace")[:300])
    else:
        for what, a, b in zip(("ended with", "printed", "said on the error stream"), plain[1], debug[1]):
            if what == "printed":
                # examples/loop's count of late beats is the computer's.
                a, b = (TARGETS.printed(program, x.decode(errors="replace")) for x in (a, b))
            if a != b:
                problems.append(f"{what} something else")
        if not re.search(r'#line \d+ "[^"]*\.zeno"', debug[2]):
            problems.append("has no mark of a .zeno file")
        c_file = Path(program.file).stem + ".c"
        wrong = wrong_marks(debug[2], c_file)
        if wrong:
            problems.append(f"marks back to {c_file} that name another line, at {wrong[:5]}")
    return f"{program.name} ({way}): " + "; ".join(problems) if problems else None


def builds(only, jobs):
    """The first half. True if every program agreed."""
    with tempfile.TemporaryDirectory(prefix="zeno-debug-") as folder:
        scratch = Path(folder)
        found = [p for p in TARGETS.programs(scratch)
                 if (p.name.startswith("examples/") or p.name.startswith("tools/targets/")) and only in p.name]
        work = [(program, way, scratch) for program in found for way in WAYS
                if way not in LEFT_OUT.get(program.name, ())]
        with ThreadPoolExecutor(jobs) as pool:
            results = list(pool.map(compare, work))
    differ = [r for r in results if r]
    for line in differ:
        print(line)
    left_out = len(found) * len(WAYS) - len(work)
    print(f"builds: {len(found)} programs, {len(WAYS)} ways, {len(work)} pairs of builds "
          f"({left_out} left out, see LEFT_OUT): "
          f"{len(work) - len(differ)} the same but for the marks, {len(differ)} different")
    return not differ


BLINK = """import shapes

function twice(n: int) -> int {
    let doubled = n * 2
    return doubled
}

var count = 0
for i in range(3) {
    count = count + twice(i)
}
print(count)
print(shapes.area(3, 4))
"""

SHAPES = """function area(w: int, h: int) -> int {
    let a = w * h
    return a
}
"""


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def board():
    """The second half. True if gdb did on the board what it should."""
    gdb = shutil.which("gdb-multiarch") or shutil.which("arm-none-eabi-gdb")
    missing = [tool for tool in ("arm-none-eabi-gcc", "qemu-system-arm") if not shutil.which(tool)]
    if not gdb:
        missing.append("gdb-multiarch (or arm-none-eabi-gdb)")
    if missing:
        print("board: not tried, for want of " + ", ".join(missing))
        return False
    with tempfile.TemporaryDirectory(prefix="zeno-debug-board-") as folder:
        place = Path(folder)
        (place / "sub").mkdir()
        (place / "sub/blink.zeno").write_text(BLINK)
        (place / "sub/shapes.zeno").write_text(SHAPES)
        built = subprocess.run([str(ZENO), "build", "--board", str(REPO / "boards/qemu-cortex-m3"), "--debug",
                                "sub/blink.zeno"], cwd=place, capture_output=True, text=True)
        if built.returncode != 0:
            print("board: the build failed:\n" + built.stdout + built.stderr)
            return False
        port = free_port()
        qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-nographic", "-semihosting",
                                 "-kernel", "blink.elf", "-S", "-gdb", f"tcp::{port}"], cwd=place,
                                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        try:
            time.sleep(1)
            commands = ["set confirm off", f"target remote :{port}", "break sub/blink.zeno:10", "continue",
                        "continue", "print z_i", "step", "next", "print z_n", "break sub/shapes.zeno:2",
                        "delete 1", "continue", "list sub/shapes.zeno:2,2", "kill"]
            words = [gdb, "-nx", "-batch", "-iex", "set debuginfod enabled off"]
            for command in commands:
                words += ["-ex", command]
            try:
                said = subprocess.run(words + ["blink.elf"], cwd=place, capture_output=True, text=True,
                                      timeout=120, stdin=subprocess.DEVNULL)
                told = said.stdout + said.stderr
            except subprocess.TimeoutExpired:
                print("board: gdb did not finish in two minutes")
                return False
        finally:
            qemu.kill()
            qemu.wait()
    wanted = ["at sub/blink.zeno:10", "10\t    count = count + twice(i)", "$1 = 1", "z_twice (z_n=",
              "$2 = 1", "Breakpoint 2, z_shapes_area (", "sub/shapes.zeno:2", "2\t    let a = w * h"]
    missing = [line for line in wanted if line not in told]
    if missing:
        print("board: gdb did not say " + ", ".join(repr(line) for line in missing) + ":\n" + told)
        return False
    print("board: gdb stopped at a line of the .zeno file on the emulated Cortex-M3, stepped into a "
          "function, showed a variable, and stopped in a module")
    return True


def main():
    parser = argparse.ArgumentParser(description="zeno build --debug: the same programs, and gdb on the board.")
    parser.add_argument("half", nargs="?", choices=["builds", "board"], help="only one half")
    parser.add_argument("--only", default="", help="only programs whose name has this text")
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 1, help="how many at once")
    args = parser.parse_args()
    if not ZENO.is_file():
        sys.exit(f"debug.py: build zeno first: there is no {ZENO}")
    good = True
    if args.half in (None, "builds"):
        good = builds(args.only, args.jobs) and good
    if args.half in (None, "board"):
        good = board() and good
    sys.exit(0 if good else 1)


if __name__ == "__main__":
    main()
