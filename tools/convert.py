#!/usr/bin/env python3
"""Check `zeno convert` on the programs of Python, C and JavaScript in
tools/convert.

Each program is converted, and then both are run: `python3 x.py`, the C
built with `cc` and run, or `node x.js`, and `zeno run x.zeno`. What the two print must
be the same, and they must end with the same code. A program whose notes
say that Zeno shows something otherwise has a file `x.expect` beside it
with what Zeno prints, and that is what is compared.

The first line of each program says how many of its pieces are kept
(`# kept: 2` in Python, `// kept: 2` in C and JavaScript), so that a
rule that stops working is seen.

    python3 tools/convert.py                 every program
    python3 tools/convert.py lists swap.c    these ones (Python unless `.c` or `.js` is said)
    python3 tools/convert.py --write-expect  write the `.expect` files anew
"""

import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
PROGRAMS = os.path.join(HERE, "convert")
ZENO = os.environ.get("ZENO", os.path.join(HERE, "..", "target", "release", "zeno"))
NODE = os.environ.get("ZENO_NODE", "node")
LANGUAGES = {".py": "Python", ".c": "C", ".js": "JavaScript", ".mjs": "JavaScript", ".cjs": "JavaScript"}


def run(command, folder):
    done = subprocess.run(command, cwd=folder, capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120)
    return done.returncode, done.stdout, done.stderr


def check(file_name, write_expect):
    name, kind = os.path.splitext(file_name)
    language = LANGUAGES[kind]
    source = os.path.join(PROGRAMS, file_name)
    with open(source, encoding="utf-8") as file:
        text = file.read()
    with tempfile.TemporaryDirectory() as folder:
        with open(os.path.join(folder, file_name), "w", encoding="utf-8") as file:
            file.write(text)
        code, report, errors = run([ZENO, "convert", file_name], folder)
        if code != 0:
            return f"`zeno convert` failed:\n{report}{errors}"
        # After a first line `#!...`, which must stay first.
        wanted = re.match(r"(?:#![^\n]*\n)?(?:#|//) kept: (\d+|all)", text)
        found = re.search(r"(\d+) kept as " + language, report)
        kept = "all" if "The whole file is kept" in report else (found.group(1) if found else "?")
        if language == "C":
            built, _, build_err = run(["cc", "-std=c11", "-O1", "-o", name, file_name, "-lm"], folder)
            if built != 0:
                return f"the C does not build:\n{build_err}"
            first_code, python_out, python_err = run([os.path.join(folder, name)], folder)
        elif language == "JavaScript":
            first_code, python_out, python_err = run([NODE, file_name], folder)
        else:
            first_code, python_out, python_err = run([sys.executable, file_name], folder)
        code, zeno_out, zeno_err = run([ZENO, "run", name + ".zeno"], folder)
        with open(os.path.join(folder, name + ".zeno"), encoding="utf-8") as file:
            zeno_text = file.read()
        expect = os.path.join(PROGRAMS, name + ".expect")
        if write_expect:
            if zeno_out != python_out:
                with open(expect, "w", encoding="utf-8") as file:
                    file.write(zeno_out)
            elif os.path.exists(expect):
                os.remove(expect)
        if os.path.exists(expect):
            with open(expect, encoding="utf-8") as file:
                python_out = file.read()
            if "Where Zeno does otherwise" not in report:
                return "it has a `.expect` file, and the report has no note that says why"
        problems = []
        if wanted and wanted.group(1) != kept:
            problems.append(f"{kept} pieces kept, and its first line says {wanted.group(1)}\n{report}")
        if not wanted:
            problems.append("its first line does not say `# kept: N`")
        if code != first_code or zeno_out != python_out:
            problems.append(
                f"the two do not print the same, or end otherwise ({first_code} and {code})\n--- {language}\n"
                + python_out + python_err[-600:] + "--- zeno run\n" + zeno_out + zeno_err[-1200:] + "--- the Zeno\n" + zeno_text
            )
        return "\n".join(problems)


def main():
    args = [arg for arg in sys.argv[1:] if not arg.startswith("--")]
    write_expect = "--write-expect" in sys.argv
    names = [arg if os.path.splitext(arg)[1] in LANGUAGES else arg + ".py" for arg in args]
    names = names or sorted(name for name in os.listdir(PROGRAMS) if os.path.splitext(name)[1] in LANGUAGES)
    # `x.expect` is found by the name before the dot, so two programs
    # may not share it.
    stems = [os.path.splitext(name)[0] for name in names]
    shared = sorted({stem for stem in stems if stems.count(stem) > 1})
    if shared:
        print(f"FAILED programs share a name before the dot: {', '.join(shared)}")
        sys.exit(1)
    failed = 0
    for name in names:
        problem = check(name, write_expect)
        if problem:
            failed += 1
            print(f"FAILED {name}: {problem}")
        else:
            print(f"ok     {name}")
    print(f"{len(names) - failed} of {len(names)} programs convert and print the same")
    sys.exit(1 if failed else 0)


main()
