#!/usr/bin/env python3
"""Hold a program built for a board to the same program built for a computer.

    python3 tools/board.py                  # every program, checked and minimal
    python3 tools/board.py checked          # only the build that checks (or: minimal)
    python3 tools/board.py --only ch12      # only programs whose name has ch12
    python3 tools/board.py --board lm3s6965evb   # only this board of boards/
    python3 tools/board.py --jobs 1         # one program at a time (one per processor otherwise)
    python3 tools/board.py --sizes          # how much flash and RAM each example takes

`zeno build --board boards/qemu-cortex-m3` makes a program for an ARM
Cortex-M3: a 32-bit processor with no floating point of its own, 256 KB
of flash, 64 KB of RAM and no system under the program. QEMU emulates
the board, so no hardware is needed. The C that `zeno build` writes must
do there what it does on a computer.

There are two boards for that chip in boards/. `qemu-cortex-m3` has the
C library under the program, and the simulated pins of a computer.
`lm3s6965evb` has a header of its own: the program prints, reads and
stops through the board, with no `printf`, and its pins are registers
of the chip. Every program is tried on both.

The programs are the ones tools/targets.py tries: every example, the
programs in tools/targets/, and every sample of the book that runs.
Each is built twice, with `zeno build --no-collector` for the computer
and with `zeno build --board` for the board (a board build has no
collector), and the two must print the same text, give the same answer
to "did it stop with an error", and if it did, give the same message.
Then the same again with `--minimal`, for the programs no check stops
(tools/minimal.py says which those are, and why they are left out).

Some programs are left out, and counted:

  - one that a build with no collector refuses, or that only `zeno run`
    can run;
  - one that is given words on its line, or reads or writes a file, or
    reads what is typed to its end: a board has no line, no files, and
    a serial port has no end, so the program waits there for ever;
  - one that does not fit in the board's memory. These are named;
  - on the board with pins of its own, one that uses the `board`
    module: a simulated pin prints a line when it changes, and a real
    one does not.

On `lm3s6965evb` the display example (examples/display/) draws on the
board's small screen, an SSD0323 that QEMU emulates. Once the program
prints `drawn`, QEMU is asked for a picture of the screen (QMP's
`screendump`), and its 128 x 64 points, a level from 0 to 15 each, are
held to examples/display/screen.expected, one hex digit a point.

There too the logger example (examples/logger/) runs with a TMP105 and a
DS1338 on the I2C bus, an SD card image and the display on SSI0, the
temperature set over QMP while it runs. Its 24 lines, the card's blocks
and SSI0's mode once it has drawn are held (decision 84.5).

There too the panel (examples/panel/) is run with its buttons pressed
over QMP (`input-send-event`; select is the key `ctrl`). Each press
waits for the line the last one printed. Seven presses, then the screen
is held to examples/panel/screen.expected; and two keys at once.

There too the knob (examples/knob/) is turned on QEMU's keys up and down,
its two pins: three clicks right and two left, a change at a time, each
once the program has said the step it took, as fast as QEMU goes and at
the chip's speed; then the screen is held to examples/knob/screen.expected.

There too the network (examples/net/) is joined to this program by
QEMU's socket network: ARP, pings of 0, 1, 33, 56, 600 and 1472 bytes,
200 UDP echoes and the broadcast that counts them, as fast as QEMU goes
and at the chip's speed.

There too Modbus over TCP (examples/modbus_tcp/) is called by this
computer's own TCP, an ordinary socket, through QEMU's user network:
a register written and read, refusals, two requests in one send, one
in two parts, two callers at once 500 times, 300 requests in one send
from each, and 30 callers in a row,
as fast as QEMU goes and at the chip's speed. A QEMU with no user
network leaves it out and says so.

There too the DHCP client (examples/dhcp/) asks QEMU's own DHCP server
for its address, must say "I am 10.0.2.15 for 86400 s, by 10.0.2.2",
and then answers 50 UDP echoes there; and the HTTP caller
(examples/http_get/) calls a server of this program's on the port its
main.zeno names, 25 times, every fifth answer long, each printed as
sent, and the thirteenth never answered, which it must give up. Both run as fast as QEMU goes and at the chip's speed. A QEMU
with no user network, or a port that is taken, leaves them out and
says so.

There too the page (examples/page/) is called by Python's own HTTP
client through QEMU's user network: the page, whose bytes are
page.html's, its status as JSON, a change
wanted and kept, a member it has not passed over, a 400 that says what
in the JSON does not fit, a 422, a 404, a head in two segments, a
request longer than it takes refused, two callers that open and say
nothing turned away once five seconds have passed, and 200 calls one
after another, each closed by the board, as fast as
QEMU goes and at the chip's speed. Then 100 callers that make TCP
hard (tools/page_callers.py: odd largest segments, small and shut
windows, lost segments, half acknowledgements, requests in two parts
or with the caller's close), two at a time, behind QEMU's socket
network, each of which must get the page's bytes; it says how much of
the memory pool the board then has cut, which must be no more than
docs/page.md argues, and asks `/status` twice: the board's own reading
of its pool must be that number, and its stack within its room. The
same callers then call a build whose page is 8,000 bytes, made in the
temporary folder, in the same pool. A QEMU with no user network leaves
it out and says so.

There too the board that tells a broker (examples/mqtt/) runs behind
QEMU's socket network with all of its network made by
tools/broker.py: the DHCP server and the router, and a name server and
an MQTT broker on other networks than the board's, so every frame to
them must go to the router's wire address and the board must never ask
the wire who has them (QEMU's user network cannot show a router). The
name is answered after answers that are none; the readings must come
each once, in order, through acknowledgements late and in parts and
windows small and shut, never past the window; setpoints come in
pieces and as fast as the window lets; a packet longer than the
board's room is passed over; the broker closes, closes in the middle
of a packet and goes silent, the name server goes silent, a lease is
renewed and one is refused, and the board must tell on after each. It
says how much of the pool was cut, which must be no more than
docs/mqtt.md argues; as fast as QEMU goes and at the chip's speed.

There too the bench supply (examples/scpi/) is told what to do in SCPI
by a real TCP of this computer on port 5025, through QEMU's user
network, and on its serial port 1 (tools/supply.py): identity, levels
set and asked in long and short forms, MIN and MAX, measurements, the
errors in order (-108 for what a command does not take), the event
bits, a line in three parts, bytes that are no text, a line too long
on the serial port (one -363, nothing of its tail read) and on TCP (its
caller reset), twenty more callers, lines made to be hard, and 500
lines of five commands, each answer held to Python's `'%+.5E'`. The
pool after them must be as it was after the first, and the most it cut
no more than docs/scpi.md argues; as fast as QEMU goes and at the
chip's speed. A QEMU with no user network leaves it out and says so.

There too the stack, built with `--stack 16384`: a first life that goes
deep, `restart()`, and a second life that reads only its own depth
(`import memory`); then a recursion that reads nothing goes past the
stack's room, and the board stops with one line, "the stack went past
its room". Then a recursion of large frames: the depth that just fits
runs, and each of the twelve past it stops with the line. Then a
recursion of small frames that reads a float at its deepest, in a room
of 3,072 bytes, 24 to 44 deep: each ends as it should or with the line.
QEMU runs these with `-d guest_errors`, and not one read or write may
come where its machine has no memory: it would drop it, not fault.

On both boards short waits are held to the board's own clock: 100
sleeps of 100 us take 10 to 20 ms, and a task of `every(300 us)` is
called 99 or 100 times in 30 ms; on `lm3s6965evb`, whose header keeps a
ticker in whole microseconds, a `ticker(100 us)` is never late in 1000
passes, `ticks()` tells the ticks that went by, and `ticker(2500 ns)`
ticks each 3 us. There too the control loop (examples/loop/) must print
its three voltages, and the inverter (examples/drive/) its three lines of
duties, with no beat late, and the meter's sums (examples/rms/) their
RMS and harmonics, with a cycle of the sums in whole numbers below
1,000 us and the same in f32 taking more than twice as long, and the
image (examples/image/) its sums as `zeno run` does, which find a bit
turned over and a piece missing, with the CRC-32 of 4,096 bytes below
4,000 us and their SHA-256 below 15,000 us (with `ZENO_NEVER=trap`,
whose checks are all there as traps, 6,000 and 60,000). The wave
(examples/wave/) prints its sums as `zeno run` does, its two buffers of
512 i16 take below 2,304 bytes of the pool, and its table of 256 i16 is
512 bytes of flash. The work list (examples/worklist/) prints what `zeno
run` prints, its task working through jobs by functions that were lent
them. A loop over a list of
12,000 bytes walks it where it lies, in a pool of 32,768. These run
under QEMU's `-icount shift=N,sleep=off`, where the clock is the count
of instructions run: what they measure is the same on every computer.

"The chip's speed" is `-icount shift=5,align=on` for `lm3s6965evb`,
whose startup.c runs its processor at 50 MHz from the crystal (an
instruction each 32 ns), and shift=7 (12.5 MHz) for `qemu-cortex-m3`,
which keeps QEMU's clock as it is after a reset.
Everywhere else their count of late beats is the machine's, and only
the rest of their lines is held to another build's.

A number with a fraction may differ after its fifteenth digit: `cosh`
and its like are the C library's, the board has another C library than
the computer, and the two need not round the last digit the same way.

This needs `arm-none-eabi-gcc` with its C library (newlib) and
`qemu-system-arm`. On Debian and Ubuntu:

    sudo apt-get install gcc-arm-none-eabi libnewlib-arm-none-eabi qemu-system-arm
"""

import binascii
import datetime
import json
import os
import re
import shutil
import subprocess
import struct
import sys
import socket
import tempfile
import threading
import time
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True  # no `__pycache__` beside the tools
import targets  # noqa: E402  (the programs, and how one is run)
import minimal  # noqa: E402  (which programs a check stops)
import page_callers  # noqa: E402  (callers of examples/page that make TCP hard)
import broker  # noqa: E402  (the network of examples/mqtt, by frames)
import supply  # noqa: E402  (the bench supply of examples/scpi, told in SCPI)
from minimal import THE_SYSTEM_STOPS, UNDEFINED  # noqa: E402  (programs with a mistake no build checks)

ZENO = targets.ZENO
BOARDS = targets.REPO / "boards"

# The boards QEMU emulates, and whether a board has pins of its own
# (a header) or the simulated ones.
OWN_PINS = {"qemu-cortex-m3": False, "lm3s6965evb": True}
NEEDS = ["arm-none-eabi-gcc", "qemu-system-arm"]

# The two builds that are compared on the board and on the computer.
KINDS = {"checked": [], "minimal": ["--minimal"]}

# A program that has not ended after this many seconds never will: one
# example blinks a light for ever. Both builds of it are stopped, and
# the two count as having done the same. The emulated chip is slower
# than the computer, so it gets longer.
LONGEST = 20
LONGEST_ON_BOARD = 90

# What QEMU itself says as this board starts.
QEMU_SAYS = "Timer with period zero, disabling\n"

# A board has no files, and what is typed to it has no end.
NEEDS_A_SYSTEM = re.compile(r"\bimport files\b|\bfrom files import\b|\bfiles\.|\bread_all\(|\bprogram\.environment\(")

# A program that uses the pins, the ports or the timers of a board.
USES_THE_BOARD = re.compile(r"^\s*(?:import board\b|from board import\b)", re.MULTILINE)

# A program that reads what is typed, from the keyboard or a serial port.
READS = re.compile(r"\binput\(|\.read_byte\(|\.has_byte\(")

# A number with a fraction, as `print` writes one.
FRACTION = re.compile(r"-?\d+\.\d+(?:e[-+]?\d+)?")

# The computer's C compiler, asked for no optimising: what the program
# does is the same, and it is compiled in a tenth of the time.
QUICK_CC = """#!/bin/sh
for word; do
    shift
    case "$word" in
        -O*) ;;
        *) set -- "$@" "$word" ;;
    esac
done
exec ${REAL_CC:-cc} -O0 -w "$@"
"""


def built(program, out_dir, words, quick_cc=None):
    """The program `zeno build` made, or (None, what it said)."""
    out_dir.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, NO_COLOR="1")
    if quick_cc:
        env["REAL_CC"] = os.environ.get("CC", "cc")
        env["CC"] = str(quick_cc)
    done = subprocess.run([str(ZENO), "build"] + words + [str(program.folder / program.file)], cwd=out_dir,
                          capture_output=True, text=True, env=env)
    if done.returncode != 0:
        return None, (done.stdout + done.stderr).strip()
    name = re.search(r"Built (\S+?)\.? ", done.stdout + " ")
    if not name:
        return None, "`zeno build` did not say what it built:\n" + done.stdout
    return out_dir / name.group(1), ""


def on_board(binary, program, more=()):
    """What a program built for the board does in QEMU: (status, printed, said).
    `more`: more words for QEMU."""
    command = ["qemu-system-arm", "-M", "lm3s6965evb", "-nographic", "-semihosting", *more, "-kernel", str(binary)]
    status, out, errors = targets.run(command, program.folder, program.stdin, timeout=LONGEST_ON_BOARD)
    return status, out, errors.replace(QEMU_SAYS, "")


DISPLAY = targets.REPO / "examples" / "display"


def qemu_until(binary, scratch, devices, until, each_line=None, at_end=None, heard=None):
    """Run a program built for lm3s6965evb on QEMU, with these `devices`
    (more words for QEMU), until it prints `until`; QMP is at hand the
    whole time. `each_line(ask, count)` is called as each line comes, and
    `at_end(ask)` once `until` is printed, with QEMU still running; what
    it gives is given back. Each line is added to `heard`, when given,
    before `each_line` hears of it. (what at_end gave, printed, what went
    wrong)."""
    sock = scratch / "qmp.sock"
    if sock.exists():
        sock.unlink()
    # What QEMU says goes to a file: a pipe nobody reads could fill and stop it.
    said = scratch / "qemu-said.txt"
    with open(said, "wb") as said_file:
        qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-serial", "stdio",
                                 "-monitor", "none", "-semihosting", "-kernel", str(binary), "-S",
                                 "-qmp", f"unix:{sock},server=on,wait=off"] + devices,
                                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=said_file)
    printed = b""
    try:
        talk = None
        for _ in range(100):  # QEMU makes the socket when it is ready
            try:
                talk = socket.socket(socket.AF_UNIX)
                talk.connect(str(sock))
                break
            except OSError:
                talk = None
                time.sleep(0.05)
        if talk is None:
            return None, "", "QEMU made no QMP socket"
        lines = talk.makefile("rw")
        lines.readline()  # QEMU's greeting

        def ask(command, **arguments):
            lines.write(json.dumps({"execute": command, "arguments": arguments}) + "\n")
            lines.flush()
            while True:
                answer = json.loads(lines.readline())
                if "return" in answer or "error" in answer:
                    return answer

        ask("qmp_capabilities")
        # Started stopped (-S), so that what each_line sets is there first.
        if each_line is not None:
            each_line(ask, 0)
        ask("cont")
        os.set_blocking(qemu.stdout.fileno(), False)
        start, seen = time.time(), 0
        while until.encode() not in printed:
            if qemu.poll() is not None or time.time() - start > LONGEST_ON_BOARD:
                # What it printed before QEMU ended is read first.
                printed += qemu.stdout.read() or b""
                if until.encode() in printed and at_end is None:
                    break
                if qemu.poll() is None:
                    how = f"in {LONGEST_ON_BOARD} s"
                else:
                    how = f"before QEMU ended with {qemu.returncode}"
                how += f"; QEMU said: {said.read_text(errors='replace').strip() or 'nothing'}"
                return None, printed.decode(errors="replace"), f"the program did not print `{until}` {how}"
            more = qemu.stdout.read()
            if more:
                printed += more
                while each_line is not None and seen < printed.count(b"\n"):
                    seen += 1
                    if heard is not None:
                        heard.append(printed.split(b"\n")[seen - 1].decode(errors="replace").strip("\r"))
                    each_line(ask, seen)
            else:
                time.sleep(0.05)
        return (at_end(ask) if at_end else None), printed.decode(errors="replace").replace("\r", ""), ""
    finally:
        qemu.kill()
        qemu.wait()


def screen_of(picture):
    """QEMU's picture of the SSD0323: rows of 128 hex digits, or None and why."""
    head, size, _, points = picture.read_bytes().split(b"\n", 3)
    if head != b"P6" or size.split() != [b"512", b"256"]:
        return None, f"QEMU's picture is not 512 x 256 points of P6: {head!r} {size!r}"
    # QEMU draws each point of the screen as 4 x 4 pixels, its level in red.
    return ["".join("%x" % (points[(y * 4 * 512 + x * 4) * 3] >> 4) for x in range(128)) for y in range(64)], ""


def screen_read(binary, scratch):
    """Run the display example on QEMU until it prints `drawn`, and read
    back its screen: (rows of 128 hex digits, or None, what went wrong)."""
    picture = scratch / "screen.ppm"
    answer, printed, why = qemu_until(binary, scratch, [], "drawn",
                                      at_end=lambda ask: ask("screendump", filename=str(picture)))
    if answer is None:
        return None, why + "; it printed:\n" + printed
    if "error" in answer:
        return None, f"QEMU gave no picture: {answer['error']}"
    return screen_of(picture)


def screen_check(scratch):
    """The display example on lm3s6965evb draws what screen.expected holds: None, or what differs."""
    program = targets.Program("examples/display", DISPLAY, "main.zeno")
    binary, said = built(program, scratch / "display", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    rows, why = screen_read(binary, scratch)
    if rows is None:
        return why
    wanted = (DISPLAY / "screen.expected").read_text().split()
    for number, (row, want) in enumerate(zip(rows, wanted)):
        if row != want:
            return f"row {number} of the screen differs:\n  drawn  {row}\n  wanted {want}"
    return None


LOGGER = targets.REPO / "examples" / "logger"
# What the logger is given to read, in thousandths of a degree: the first
# before it starts, the next after every fourth line it prints.
TEMPERATURES = [21500, 22000, 22500, 23000, 23500, 24000]
LOGGED = re.compile(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d,(-?\d+\.\d\d)")


# What the logger's four devices answer, step by step, printed: run when
# the logger check fails, so that a QEMU that answers otherwise shows how.
LOGGER_PROBE = """from board import spi, i2c, pin

function exchange(bus: SPI, byte: int) -> int {
    return int(bus.transfer([u8(byte)])[0])
}

function command(bus: SPI, number: int, argument: int, check: int) -> list[int] {
    bus.write([0xFF, u8(0x40 | number), (argument >> 24) & 0xFF, (argument >> 16) & 0xFF, (argument >> 8) & 0xFF, argument & 0xFF, u8(check)])
    let seen: list[int] = []
    for turn in range(8) {
        let answer = exchange(bus, 0xFF)
        seen.append(answer)
        if answer & 0x80 == 0 {
            return seen
        }
    }
    return seen
}

# The card started again from CMD0, with or without CMD16, and block 0
# asked for: every answer, and how long the data token takes.
function card(select: Pin, length: bool) {
    select.on()
    let slow = spi(0, 400 kHz)
    slow.read(10)
    select.off()
    print(f"CMD0 {command(slow, 0, 0, 0x95)}")
    print(f"CMD8 {command(slow, 8, 0x1AA, 0x87)} then {slow.read(4)}")
    var answer: list[int] = []
    for turn in range(20) {
        command(slow, 55, 0, 0x65)
        answer = command(slow, 41, 0x4000_0000, 0xFF)
        if answer[len(answer) - 1] == 0 {
            break
        }
    }
    print(f"ACMD41 {answer}")
    print(f"CMD58 {command(slow, 58, 0, 0xFF)} then {slow.read(4)}")
    if length {
        print(f"CMD16 {command(slow, 16, 512, 0xFF)}")
    }
    let fast = spi(0, 1 MHz)
    print(f"CMD17 at 0 {command(fast, 17, 0, 0xFF)}")
    var waited = 0
    var got = 0xFF
    for turn in range(250) {
        got = exchange(fast, 0xFF)
        waited += 1
        if got != 0xFF {
            break
        }
    }
    print(f"token {got} after {waited}")
    if got == 0xFE {
        let block = fast.read(514)
        print(f"first bytes {block.slice(0, 8)}")
    } else {
        print(f"CMD13 {command(fast, 13, 0, 0xFF)} then {exchange(fast, 0xFF)}")
    }
    select.on()
    fast.write([0xFF])
}

let wire = i2c(0, 100 kHz)
print(f"i2c answers 0x48 {wire.answers(0x48)} 0x68 {wire.answers(0x68)}")
print(f"i2c 0x48 config write {wire.write(0x48, [1, 0x60])}")
print(f"i2c 0x48 read {wire.write_read(0x48, [0], 2)}")
print(f"i2c 0x68 read {wire.write_read(0x68, [0], 7)}")
let select = pin(24)
print("with CMD16:")
card(select, true)
print("without CMD16:")
card(select, false)
print("probed")
# Kept running, so that QEMU can be asked what it holds.
while true {
}
"""


# What the probe asks QEMU at its end: its tree of devices, cut to the
# I2C buses and what is on them.
def qtree_of(ask):
    tree = ask("human-monitor-command", **{"command-line": "info qtree"}).get("return", "")
    kept = [line for line in tree.splitlines() if re.search(r"i2c|tmp105|ds1338|ssd0303|40020|40021|address", line)]
    return "\n".join(kept)


def logger_probe(scratch, devices):
    """What LOGGER_PROBE printed on QEMU with these devices."""
    folder = scratch / "logger-probe"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "main.zeno").write_text(LOGGER_PROBE)
    program = targets.Program("logger-probe", folder, "main.zeno")
    binary, said = built(program, folder / "out", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "the probe was not built:\n" + said
    # QEMU's own account of the card, and of what the program did wrong
    # by its model's lights, goes to its error stream.
    traced = devices + ["-trace", "sdcard_*", "-trace", "ssi_sd*", "-d", "guest_errors"]
    tree, printed, why = qemu_until(binary, folder, traced, "probed", at_end=qtree_of)
    said = (folder / "qemu-said.txt").read_text(errors="replace").splitlines()
    first = next((at for at, line in enumerate(said) if "CMD16" in line or "CMD 16" in line or "cmd 16" in line.lower()), max(0, len(said) - 150))
    # A line said many times over is said once, with the count.
    trace = []
    for line in said[first:]:
        if trace and trace[-1][0] == line:
            trace[-1][1] += 1
        else:
            trace.append([line, 1])
    trace = "\n".join(line + (f"   (x{count})" if count > 1 else "") for line, count in trace[:200])
    return (printed + (("\n" + why) if why else "") + "\nThe I2C buses in QEMU's tree:\n" + (tree or "(no tree)")
            + f"\nQEMU's trace from CMD16 on ({len(said)} lines in all):\n" + trace)


# QEMU builds whose emulated SD card is known not to do what a card does,
# so the logger and the volume of examples/fat are left out on them, with
# the reason (decisions 84.5 and 85.5).
# On QEMU 10.2.1 (GitHub's ubuntu-26.04) the card answers ACMD41 and
# CMD58 with 0, as a card that is ready does, and then calls CMD16, CMD17
# and CMD13 illegal: its trace says "SPI: CMD17 in a wrong state: ready"
# and "CMD13 in a wrong mode: identification". A card in SPI mode is in
# its transfer state once ACMD41 answers 0, so no driver can read it.
LOGGER_LEFT_OUT = {
    "10.2.1": "the model's card gives no data after CMD17 (its trace: \"SPI: CMD17 in a wrong state: ready\", "
              "after ACMD41 and CMD58 answered 0)",
}


def qemu_version():
    """The version `qemu-system-arm --version` says, as "8.2.2", or ""."""
    try:
        said = subprocess.run(["qemu-system-arm", "--version"], capture_output=True, text=True, timeout=30).stdout
    except (OSError, subprocess.SubprocessError):
        return ""
    found = re.search(r"version (\d+\.\d+\.\d+)", said)
    return found.group(1) if found else ""


FAT = targets.REPO / "examples" / "fat"
# What is on the image before the program runs: one file, of two clusters.
FAT_README = b"Zeno reads this from a FAT16 card.\n" + b"Second line.\n" * 40
FAT_LINES = "".join("2026-12-10 08:15:%02d,%.2f\n" % (n, 20 + n / 4) for n in range(40)).encode()
# The geometry mkfs.vfat -F 16 -s 1 gives 4 MB: 8192 sectors, one to a
# cluster, one reserved, two tables of 32 sectors, 512 entries.
FAT_SECTORS, FAT_TABLE, FAT_TABLES, FAT_ROOT_ENTRIES = 8192, 32, 2, 512
FAT_ROOT = 1 + FAT_TABLES * FAT_TABLE
FAT_DATA = FAT_ROOT + FAT_ROOT_ENTRIES * 32 // 512


def fat_image():
    """A FAT16 image made here, by the layout of Microsoft's FAT
    specification, with README.TXT on it (decision 85.5)."""
    image = bytearray(FAT_SECTORS * 512)
    boot = bytes([0xEB, 0x3C, 0x90]) + b"MKFS.FAT" + (512).to_bytes(2, "little") + bytes([1]) \
        + (1).to_bytes(2, "little") + bytes([FAT_TABLES]) + FAT_ROOT_ENTRIES.to_bytes(2, "little") \
        + FAT_SECTORS.to_bytes(2, "little") + bytes([0xF8]) + FAT_TABLE.to_bytes(2, "little") \
        + (32).to_bytes(2, "little") + (64).to_bytes(2, "little") + bytes(8) \
        + bytes([0x80, 0, 0x29]) + (0x2026_1210).to_bytes(4, "little") + b"NO NAME    " + b"FAT16   "
    image[:len(boot)] = boot
    image[510:512] = b"\x55\xaa"
    clusters = (len(FAT_README) + 511) // 512
    chain = [0xFFF8, 0xFFFF] + [2 + k + 1 for k in range(clusters - 1)] + [0xFFFF]
    for copy in range(FAT_TABLES):
        at = (1 + copy * FAT_TABLE) * 512
        for k, value in enumerate(chain):
            image[at + 2 * k:at + 2 * k + 2] = value.to_bytes(2, "little")
    entry = b"README  TXT" + bytes([0x20]) + bytes(14) + (2).to_bytes(2, "little") + len(FAT_README).to_bytes(4, "little")
    image[FAT_ROOT * 512:FAT_ROOT * 512 + 32] = entry
    image[FAT_DATA * 512:FAT_DATA * 512 + len(FAT_README)] = FAT_README
    return image


def fat_read_back(image):
    """The files of the image's first folder, each read along its chain, or
    what is wrong: the two tables must be the same and every chain end."""
    tables = [image[(1 + copy * FAT_TABLE) * 512:(1 + (copy + 1) * FAT_TABLE) * 512] for copy in range(FAT_TABLES)]
    if any(table != tables[0] for table in tables):
        return None, "the two tables differ"
    table = tables[0]
    clusters = FAT_SECTORS - FAT_DATA
    files = {}
    for place in range(FAT_ROOT_ENTRIES):
        entry = image[FAT_ROOT * 512 + place * 32:FAT_ROOT * 512 + place * 32 + 32]
        if entry[0] == 0:
            break
        if entry[0] == 0xE5 or entry[11] & 0x18:
            continue
        name = entry[:8].decode().strip() + "." + entry[8:11].decode().strip()
        cluster, size = int.from_bytes(entry[26:28], "little"), int.from_bytes(entry[28:32], "little")
        data, seen = bytearray(), set()
        while size and cluster < 0xFFF8:
            if cluster < 2 or cluster >= clusters + 2 or cluster in seen:
                return None, f"the chain of {name} does not end: it reaches cluster {cluster}"
            seen.add(cluster)
            sector = FAT_DATA + cluster - 2
            data += image[sector * 512:sector * 512 + 512]
            cluster = int.from_bytes(table[2 * cluster:2 * cluster + 2], "little")
        if len(data) < size:
            return None, f"the chain of {name} holds {len(data)} bytes and its entry says {size}"
        files[name] = bytes(data[:size])
    return files, ""


def fat_check(scratch):
    """examples/fat on lm3s6965evb with an image made here on the SD card
    (decision 85.5): None, or what is wrong. Held: what it printed; then,
    read back here, both tables the same, every chain ending, README.TXT
    as it was and LOG.CSV the 40 lines; fsck.vfat finds nothing, where
    the machine has it."""
    program = targets.Program("examples/fat", FAT, "main.zeno")
    binary, said = built(program, scratch / "fat", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    image = scratch / "fat-sd.img"
    image.write_bytes(fat_image())
    _, printed, why = qemu_until(binary, scratch, ["-drive", f"file={image},if=sd,format=raw"], "done")
    if why:
        return why + "; it printed:\n" + printed
    wanted = [f"{FAT_SECTORS - FAT_DATA} clusters of 512 bytes", f"README.TXT   {len(FAT_README):>7}",
              FAT_README.decode().strip(), f"LOG.CSV is {len(FAT_LINES)} bytes from cluster 4", "done"]
    if printed.strip() != "\n".join(wanted):
        return "it should print:\n" + "\n".join(wanted) + "\nit printed:\n" + printed
    files, why = fat_read_back(image.read_bytes())
    if files is None:
        return why
    if files.get("README.TXT") != FAT_README:
        return "README.TXT is not what it was"
    if files.get("LOG.CSV") != FAT_LINES:
        return f"LOG.CSV is not the 40 lines: {files.get('LOG.CSV', b'(none)')[:200]!r}"
    if shutil.which("fsck.vfat"):
        checked = subprocess.run(["fsck.vfat", "-n", str(image)], capture_output=True, text=True)
        if checked.returncode != 0:
            return "fsck.vfat finds the image wrong:\n" + checked.stdout + checked.stderr
        return None
    print("lm3s6965evb, the volume: fsck.vfat is not on this machine, so the image was read back here only")
    return None


METER = targets.REPO / "examples" / "meter"
# What the meter at station 7 reads, in turn: volts in tenths, amps in
# hundredths, energy in Wh. The fifth is above the master's 5 A.
METER_READINGS = [(2305, 125, 123456), (2298, 131, 123457), (2301, 140, 123459), (2290, 250, 123460),
                  (2287, 612, 123470), (2280, 30, 123471), (2311, 0, 123471), (2400, 65535, 4000000000)]
# What the meter does with each request that comes, in turn; past the
# end it answers. A slow answer comes a byte at a time, noise is two
# bytes more after the reply.
METER_SCRIPT = ["answer", "answer", "silent", "answer", "broken", "answer", "refuse", "answer",
                "slow", "answer", "answer", "silent", "silent", "silent", "noise", "answer", "answer"]


def meter_crc(data):
    """The check of Modbus RTU, low byte first."""
    crc = 0xFFFF
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = (crc >> 1) ^ 0xA001 if crc & 1 else crc >> 1
    return struct.pack("<H", crc)


def meter_play(server, seen, wanted):
    """The meter on UART1's socket: each request is answered by the
    script, and what the master should print is worked out from it, as
    the master's rules say (three tries to a round, the trip written once
    in the round that read more than 5 A)."""
    talk, _ = server.accept()
    held, n, r, round_, tries, last = b"", 0, 0, 0, 0, None
    counts = {"silent": 0, "broken": 0, "refused": 0}
    trip = 0
    while True:
        data = talk.recv(64)
        if not data:
            break
        held += data
        while len(held) >= 8:
            request, held = held[:8], held[8:]
            station, code, start, count = struct.unpack(">BBHH", request[:6])
            what = METER_SCRIPT[n] if n < len(METER_SCRIPT) else "answer"
            seen.append((request.hex(), meter_crc(request[:6]) == request[6:], what))
            n += 1
            if code == 6:
                trip = count
                talk.sendall(request)
                wanted.append(f"{round_}: tripped")
                round_, tries = round_ + 1, 0
                continue
            volts, amps, energy = METER_READINGS[r % len(METER_READINGS)]
            body = struct.pack(">BBBHHI", station, 3, 8, volts, amps, energy)
            whole = body + meter_crc(body)
            if what == "silent":
                counts["silent"] += 1
                last = "Silent"
            elif what == "broken":
                talk.sendall(whole[:-1] + bytes([whole[-1] ^ 0x55]))
                counts["broken"] += 1
                last = "Broken"
            elif what == "refuse":
                body = struct.pack(">BBB", station, 0x83, 2)
                talk.sendall(body + meter_crc(body))
                counts["refused"] += 1
                last = "Refused"
            else:
                if what == "slow":
                    for byte in whole:
                        talk.sendall(bytes([byte]))
                elif what == "noise":
                    talk.sendall(whole + b"\x00\x99")
                else:
                    talk.sendall(whole)
                wanted.append("%d: %.1f V %.2f A %d Wh" % (round_, volts / 10, amps / 100, energy))
                r += 1
                if amps > 500 and trip == 0:
                    tries = 0
                    continue  # the write comes next, in the same round
                round_, tries = round_ + 1, 0
                continue
            tries += 1
            if tries == 3:
                wanted.append(f"{round_}: lost ({last})")
                round_, tries = round_ + 1, 0
    wanted.append("silent %d, broken %d, refused %d" % (counts["silent"], counts["broken"], counts["refused"]))
    wanted.append("done")


def meter_check(scratch):
    """examples/meter on lm3s6965evb, with the meter played here on UART1
    (decision 86.4): None, or what is wrong. Held: every request has a
    right check, and the lines printed are those the script makes the
    master print. Nothing here waits a fixed time: the master's 50 ms are
    the board's clock, and a slow answer comes a byte at a time."""
    program = targets.Program("examples/meter", METER, "main.zeno")
    binary, said = built(program, scratch / "meter", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    path = scratch / "uart1.sock"
    if path.exists():
        path.unlink()
    server = socket.socket(socket.AF_UNIX)
    server.bind(str(path))
    server.listen(1)
    seen, wanted = [], []
    meter = threading.Thread(target=meter_play, args=(server, seen, wanted), daemon=True)
    meter.start()
    _, printed, why = qemu_until(binary, scratch, ["-serial", f"unix:{path}"], "done")
    # QEMU has ended, so the meter has seen the end of the line.
    meter.join(timeout=10)
    server.close()
    if why:
        return why + "; it printed:\n" + printed
    got = [line for line in printed.strip().split("\n") if line]
    if not seen or not all(right for _, right, _ in seen):
        return "a request came with a wrong check: " + ", ".join(request for request, right, _ in seen if not right)
    if got != wanted:
        return ("it should print:\n" + "\n".join(wanted) + "\nit printed:\n" + printed
                + "\nthe requests:\n" + "\n".join(f"{request} {what}" for request, _, what in seen))
    return None


MODEM = targets.REPO / "examples" / "modem"
# What the modem played on UART1 answers each command with; the echo of
# the command first, as a modem does until it is told `ATE0`.
MODEM_ANSWERS = {
    b"AT+CSQ": b"AT+CSQ\r\r\n+CSQ: 23,99\r\n\r\nOK\r\n",
    b"AT+CCLK?": b"AT+CCLK?\r\r\n+CCLK: \"26/12/20,13:05:22+22\"\r\n\r\nOK\r\n",
}
MODEM_TEXT = "Pump 2 stopped: 1.8 bar, 42 \u00b0C".encode() + b"\x1a"
MODEM_SAID = """what        value  note
signal         23  excellent, -67 dBm
clock    13:05:22  2026-12-20, zone +330 min
message         7  sent
done
"""


def modem_play(server, heard):
    """The modem on UART1's socket: a command ends at "\\r"; `AT+CMGS`
    is answered with the prompt `> `, and the text that follows ends at
    Ctrl-Z, 0x1A. What it was sent goes into `heard`."""
    talk, _ = server.accept()
    held, texting = b"", False
    while True:
        data = talk.recv(64)
        if not data:
            break
        held += data
        while True:
            if texting:
                end = held.find(b"\x1a")
                if end < 0:
                    break
                heard.append(held[:end + 1])
                held, texting = held[end + 1:], False
                talk.sendall(b"\r\n+CMGS: 7\r\n\r\nOK\r\n")
                continue
            end = held.find(b"\r")
            if end < 0:
                break
            command, held = held[:end], held[end + 1:]
            heard.append(command)
            if command.startswith(b"AT+CMGS="):
                texting = True
                talk.sendall(b"\r\n> ")
            else:
                talk.sendall(MODEM_ANSWERS.get(command, b"\r\nERROR\r\n"))


def modem_check(scratch):
    """examples/modem on lm3s6965evb, with a modem played here on UART1:
    None, or what is wrong. Held: the commands come as they are written,
    the message is its UTF-8 bytes and Ctrl-Z, and the report lines up
    as `zeno run` lines it up (118.14)."""
    program = targets.Program("examples/modem", MODEM, "main.zeno")
    binary, said = built(program, scratch / "modem", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    path = scratch / "uart1.sock"
    if path.exists():
        path.unlink()
    server = socket.socket(socket.AF_UNIX)
    server.bind(str(path))
    server.listen(1)
    heard = []
    modem = threading.Thread(target=modem_play, args=(server, heard), daemon=True)
    modem.start()
    _, printed, why = qemu_until(binary, scratch, ["-serial", f"unix:{path}"], "done")
    modem.join(timeout=10)
    server.close()
    if why:
        return why + "; it printed:\n" + printed
    wanted = [b"AT+CSQ", b"AT+CCLK?", b'AT+CMGS="+4912345678"', MODEM_TEXT]
    if heard != wanted:
        return f"the modem was sent {heard!r}, and not {wanted!r}"
    if printed.replace("\r", "") != MODEM_SAID:
        return "it should print:\n" + MODEM_SAID + "it printed:\n" + printed
    return None


# The flood (decision 87.1): 5,000 bytes sent to UART1 at once, while
# the program sleeps 37 ms a round and then takes more than a ring holds.
# So the ring fills, the interrupt turns itself off with bytes left in
# the UART's queue, and the read that makes room turns it on again.
FLOOD = """import time
from board import serial

let line = serial(1, 115200 baud)
line.write_bytes([0x47])
var got = 0
var sum = 0
var wrong = 0
var rounds = 0
var most = 0
while got < 5000 {
    time.sleep(37 ms)
    var took = 0
    while line.has_byte() and took < 300 + rounds * 13 {
        let byte = line.read_byte()
        if byte is not none {
            if byte != (got * 7 + got // 256) & 0xFF {
                wrong += 1
            }
            sum += byte
            got += 1
            took += 1
        }
    }
    most = max(most, took)
    rounds += 1
}
print(f"{got} bytes, sum {sum}, wrong {wrong}, most in a round {most}")
print("done")
"""
FLOOD_BYTES = bytes((n * 7 + n // 256) & 0xFF for n in range(5000))


def flood_send(server):
    """UART1's other end: at the program's first byte, the whole flood."""
    talk, _ = server.accept()
    talk.recv(1)
    talk.sendall(FLOOD_BYTES)
    while talk.recv(64):
        pass


def flood_check(scratch):
    """The flood on lm3s6965evb: None, or what is wrong. Held: every byte
    comes, in order, and some round took more than the ring's 256, so
    the interrupt was turned on again by a read."""
    folder = scratch / "flood"
    folder.mkdir(exist_ok=True)
    (folder / "flood.zeno").write_text(FLOOD)
    program = targets.Program("the flood", folder, "flood.zeno")
    binary, said = built(program, folder, ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    path = scratch / "flood.sock"
    if path.exists():
        path.unlink()
    server = socket.socket(socket.AF_UNIX)
    server.bind(str(path))
    server.listen(1)
    sender = threading.Thread(target=flood_send, args=(server,), daemon=True)
    sender.start()
    _, printed, why = qemu_until(binary, scratch, ["-serial", f"unix:{path}"], "done")
    sender.join(timeout=10)
    server.close()
    if why:
        return why + "; it printed:\n" + printed
    found = re.match(r"5000 bytes, sum (\d+), wrong 0, most in a round (\d+)\ndone", printed.strip())
    if found is None or int(found.group(1)) != sum(FLOOD_BYTES) or int(found.group(2)) <= 256:
        return f"it should print 5000 bytes, sum {sum(FLOOD_BYTES)}, wrong 0, and more than 256 in a round; it printed:\n" + printed
    return None


UPDATE = targets.REPO / "examples" / "update"
# What the update's sender does to a block, by its number: sends it late
# (the receiver asks again), broken, half of it, with its ACK lost (so it
# comes twice), twice broken, or with a wrong number. As
# examples/update/tests.zeno has them.
UPDATE_FAULTS = {1: ["late"], 3: ["broken"], 4: ["half"], 6: ["lost"], 9: ["broken", "broken"], 12: ["number"]}
UPDATE_SIZE = 5000
# QEMU builds on which the update is left out, with the reason (decision
# 87.4). On QEMU 10.2.1 (GitHub's ubuntu-26.04) the board has a second
# I2C controller, at 0x40021000, and the chip lands on its bus even when
# it is named onto `i2c`: QEMU's tree shows it there, and the program's
# bus 0 is the first controller. The restart and the storage are still
# checked there, by the second life (RESTART below).
UPDATE_LEFT_OUT = {
    "10.2.1": "the at24c-eeprom lands on the bus of the second I2C controller (0x40021000), which 8.2.2 does not have, "
              "even when it is named onto `i2c` (QEMU's tree shows it there)",
}

# The clock chip (decision 109) is on I2C too, and on QEMU 10.2.1 the
# ds1338 lands on the second controller's bus as the at24c-eeprom does.
CLOCK_LEFT_OUT = {
    "10.2.1": "the ds1338 lands on the bus of the second I2C controller (0x40021000), which 8.2.2 does not have, "
              "even when it is named onto `i2c` (QEMU's tree shows it there)",
}

# The second life (decisions 87.2 and 87.3): a program that notes in the
# storage how many lives it has had, and restarts until it has had
# three. What the storage holds outlasts each restart; the first life
# finds it erased.
RESTART = """from board import restart, storage

let notes = storage(4)
let lives = notes.read(0, 1)[0]
if lives == 255 {
    print("the first life finds the storage erased")
    notes.write(0, [1])
    restart()
}
print(f"life {lives + 1}")
if lives < 2 {
    notes.write(0, [u8(lives + 1)])
    restart()
}
print("done")
"""


def restart_check(scratch):
    """RESTART on lm3s6965evb: None, or what is wrong."""
    folder = scratch / "restart"
    folder.mkdir(exist_ok=True)
    (folder / "lives.zeno").write_text(RESTART)
    program = targets.Program("the second life", folder, "lives.zeno")
    binary, said = built(program, folder, ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    _, printed, why = qemu_until(binary, scratch, [], "done")
    if why:
        return why + "; it printed:\n" + printed
    wanted = "the first life finds the storage erased\nlife 2\nlife 3\ndone"
    if printed.strip() != wanted:
        return "it should print:\n" + wanted + "\nit printed:\n" + printed
    return None


# The stack (decisions 99.5 and 99.8), built with `--stack 16384`: its
# room is the first 16,384 bytes of the RAM. A first life that goes
# deep, `restart()`, and a second life that reads only its own depth,
# since each start fills the room again (QEMU keeps the RAM over a
# restart); then a recursion that reads nothing goes past the room and
# stops with one line and status 1.
STACK_ROOM = 16384
STACK = """from board import restart, storage
import memory

function deep(n: int) -> int {
    if n == 0 {
        return 0
    }
    let x = deep(n - 1)
    return (x * x + n) % 1000
}

let notes = storage(4)
let life = notes.read(0, 1)[0]
if life == 255 {
    notes.write(0, [1])
    print(f"first life: {deep(300)}")
    print(f"stack {memory.stack_most()} of {memory.stack_size()}")
    restart()
}
print(f"stack {memory.stack_most()} of {memory.stack_size()}")
print(f"second life: {deep(1000000)}")
"""

# Frames of every size (the review of 99.5): a recursion `depth` deep that
# makes a float into text at its deepest, where the runtime's frames are
# large. With `--stack` the depth that just fits runs, and each of the
# next twelve stops with the line, whatever frame crosses the floor.
STACK_OVER = """import memory

function deep(n: int, x: float) -> int {
    if n == 0 {
        let s = f"{x}"
        return len(s)
    }
    return deep(n - 1, x) + 1
}

print(deep(DEPTH, 3.25e-7))
print(f"after {memory.stack_most()} of {memory.stack_size()}")
"""


# A recursion that reads a float at its deepest, with no `import memory`
# (the review of 99.8): registers the processor saved under the RAM, had
# it let them be written there, would come back wrong.
STACK_READS = """import time

function deep(n: int, text: str) -> float raises ValueError {
    if n == 0 {
        return float(text)
    }
    return deep(n - 1, text) + 1.0
}

print(deep(DEPTH, "3.25e-7") > 0.0)
print("done")
time.sleep(100 ms)
"""

# What QEMU says, with `-d guest_errors`, of a read or a write where its
# machine has no memory: it drops the write, gives the read anything,
# and does not fault. With `--stack` none may come.
NO_MEMORY = "Invalid"


def stack_over(folder, depth, source=STACK_OVER, room=STACK_ROOM, ran="after "):
    """`source` `depth` deep with `--stack room`: "runs" (status 0 and
    `ran` printed), "stops" (the line and status 1), or what else it did.
    Either way, not one access where there is no memory."""
    here = folder / f"{room}-{depth}"
    here.mkdir(exist_ok=True)
    (here / "over.zeno").write_text(source.replace("DEPTH", str(depth)))
    program = targets.Program(f"the stack, {depth} deep", here, "over.zeno")
    binary, said = built(program, here, ["--board", str(BOARDS / "lm3s6965evb"), "--stack", str(room)])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    status, printed, errors = on_board(binary, program, ["-d", "guest_errors"])
    lost = [line for line in errors.splitlines() if NO_MEMORY in line]
    if lost:
        return f"{len(lost)} reads or writes where there is no memory, the first: {lost[0]}"
    if status == 0 and ran in printed:
        return "runs"
    if status == 1 and errors.strip() == f"error: the stack went past its room: it is {room} bytes":
        return "stops"
    return f"it ended with {status}, printed {printed.strip()!r} and said {errors.strip()!r}"


def stack_check(scratch):
    """STACK and STACK_OVER on lm3s6965evb: None, or what is wrong."""
    folder = scratch / "stack"
    folder.mkdir(exist_ok=True)
    (folder / "lives.zeno").write_text(STACK)
    program = targets.Program("the stack", folder, "lives.zeno")
    binary, said = built(program, folder, ["--board", str(BOARDS / "lm3s6965evb"), "--stack", str(STACK_ROOM)])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    status, printed, errors = on_board(binary, program, ["-d", "guest_errors"])
    lost = [line for line in errors.splitlines() if NO_MEMORY in line]
    if lost:
        return f"{len(lost)} reads or writes where there is no memory, the first: {lost[0]}"
    lines = (printed + errors).replace("\r", "").strip().splitlines()
    readings = [re.fullmatch(r"stack (\d+) of (\d+)", line) for line in lines]
    readings = [(int(m.group(1)), int(m.group(2))) for m in readings if m]
    how = "; it printed:\n" + "\n".join(lines)
    if status != 1 or len(readings) != 2 or lines[0] != "first life: 900":
        return f"it ended with {status}" + how
    (first, room), (second, room_again) = readings
    if not (room == room_again == STACK_ROOM and 0 < second < first < room):
        return f"the second life should read less of the stack than the first, in a room of {STACK_ROOM}" + how
    if lines[-1] != f"error: the stack went past its room: it is {STACK_ROOM} bytes":
        return "the recursion past the room should end with one line" + how
    # The deepest that fits, found by halves, then the twelve past it.
    low, high = 1, 400
    if stack_over(folder, low) != "runs" or stack_over(folder, high) != "stops":
        return f"{low} deep should run and {high} stop: {stack_over(folder, low)}, {stack_over(folder, high)}"
    while high - low > 1:
        middle = (low + high) // 2
        did = stack_over(folder, middle)
        if did not in ("runs", "stops"):
            return f"{middle} deep: {did}"
        low, high = (middle, high) if did == "runs" else (low, middle)
    for depth in range(high, high + 12):
        did = stack_over(folder, depth)
        if did != "stops":
            return f"{low} deep fits, and {depth} deep should stop with the line: {did}"
    # Small frames that read what they saved, in a room of 3,072 bytes:
    # each depth ends as it should or with the line.
    for depth in range(24, 45):
        did = stack_over(folder, depth, STACK_READS, 3072, "done")
        if did not in ("runs", "stops"):
            return f"a recursion that reads a float {depth} deep, in a room of 3072 bytes: {did}"
    STACK_FITS.append(low)
    return largest_pool(folder)


# The six readings, in a build with no `--stack`, of a program that
# has a pool: a list.
READINGS = """import memory
let kept: list[u8] = [1, 2, 3]
print(len(kept))
print(f"pool {memory.pool_taken()} of {memory.pool_size()}")
print(f"stack {memory.stack_most()} of {memory.stack_size()}")
"""


def largest_pool(folder):
    """READINGS with the largest `--pool` that builds without `--stack`
    (found by halves, in steps of 8): the board starts, its stack is
    the least room the link allows or a few bytes more, and its deepest
    is under that. Where the variables end past `_heap_end`, `_sbrk`
    says no, and the floor is the end of the variables (99.5)."""
    here = folder / "largest"
    here.mkdir(exist_ok=True)
    (here / "readings.zeno").write_text(READINGS)
    program = targets.Program("the stack at the largest pool", here, "readings.zeno")

    def build(pool):
        return built(program, here / str(pool), ["--board", str(BOARDS / "lm3s6965evb"), "--pool", str(pool)])

    low, high = 8192, 65536
    if build(low)[0] is None or build(high)[0] is not None:
        return f"--pool {low} should build and --pool {high} not"
    while high - low > 8:
        middle = (low + high) // 16 * 8
        low, high = (middle, high) if build(middle)[0] is not None else (low, middle)
    binary, _ = build(low)
    status, printed, errors = on_board(binary, program, ["-d", "guest_errors"])
    lost = [line for line in errors.splitlines() if NO_MEMORY in line]
    if lost:
        return f"--pool {low}: {len(lost)} reads or writes where there is no memory, the first: {lost[0]}"
    lines = printed.replace("\r", "").strip().splitlines()
    stack = re.fullmatch(r"stack (\d+) of (\d+)", lines[-1]) if lines else None
    how = f"--pool {low}, the largest that builds, ended with {status} and printed {printed.strip()!r}"
    if status != 0 or len(lines) != 3 or lines[0] != "3" or not lines[1].startswith("pool ") or not lines[1].endswith(f" of {low}") or stack is None:
        return how
    most, size = int(stack.group(1)), int(stack.group(2))
    if not (4096 <= size < 4096 + 64 and 0 < most < size):
        return f"the stack should be 4096 bytes or a few more, its deepest under it: {how}"
    LARGEST_POOL.append((low, most, size))
    return None


STACK_FITS = []   # the deepest STACK_OVER that fits in the room
LARGEST_POOL = []   # (pool, stack_most, stack_size) at the largest pool


# The board's clock never goes back (decision 73.8): with interrupts
# held off, the clock is read, SysTick is watched until it has begun its
# next millisecond, and the clock is read again. The program ends with 2
# when the second reading is behind the first. It is C, with the board's
# own files: the clock of a board with a header is its
# `zeno_board_micros`, and that of the board with the simulated pins is
# `clock_gettime`, as the runtime reads them.
CLOCK_BACK = """#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#ifdef BOARD_HEADER
#define ZENO_LED 13
#include "board.h"
static uint64_t board_now(void) { return zeno_board_micros() * 1000u; }
#else
#include <time.h>
static uint64_t board_now(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (uint64_t)now.tv_sec * 1000000000u + (uint64_t)now.tv_nsec;
}
#endif
#define SYSTICK_CURRENT (*(volatile uint32_t *)0xE000E018u)

int main(int count, char **words) {
    (void)count;
    (void)words;
    for (int round = 0; round < 20; round++) {
        __asm__ volatile("cpsid i" ::: "memory");
        uint64_t before = board_now();
        uint32_t last = SYSTICK_CURRENT;
        for (;;) {
            uint32_t here = SYSTICK_CURRENT;
            if (here > last) break;
            last = here;
        }
        uint64_t after = board_now();
        __asm__ volatile("cpsie i" ::: "memory");
        if (after < before) return 2;
    }
    uint64_t last = board_now();
    for (int reading = 0; reading < 100000; reading++) {
        uint64_t here = board_now();
        if (here < last) return 3;
        last = here;
    }
    return 0;
}
"""


# QEMU at the speed of lm3s6965evb's processor, 50 MHz, an instruction
# each 32 ns, held to this computer's clock: for the checks whose
# computer answers the board as it goes.
CHIP_SPEED = ["-icount", "shift=5,align=on"]


def board_words(folder):
    """What `zeno.board` in `folder` says, as {word: [words in quotes]}."""
    said = {}
    for line in (folder / "zeno.board").read_text().splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            word, _, rest = line.partition(" ")
            said.setdefault(word, []).extend(re.findall(r'"([^"]*)"', rest))
    return said


def clock_check(scratch, board):
    """CLOCK_BACK on `board`: None, or what is wrong."""
    folder = BOARDS / board
    said = board_words(folder)
    source = scratch / f"clock-{board}.c"
    source.write_text(CLOCK_BACK)
    binary = scratch / f"clock-{board}.elf"
    header = ["-DBOARD_HEADER", "-I", str(folder)] if said.get("header") else []
    command = ([said["compiler"][0]] + said.get("flags", []) + header + [str(source)]
               + [str(folder / name) for name in said.get("sources", [])]
               + ["-T", str(folder / said["script"][0])] + said.get("link", []) + ["-o", str(binary)])
    made = subprocess.run(command, capture_output=True, text=True)
    if made.returncode != 0:
        return "it does not build:\n" + made.stderr
    # At QEMU's own pace, and with few nanoseconds an instruction, where
    # QEMU's SysTick shows its count begun again a little before its
    # interrupt waits: a reading in between must not go back.
    for how, words in (("", []), (" under -icount shift=0", ["-icount", "shift=0,sleep=off"]),
                       (" under -icount shift=3", ["-icount", "shift=3,sleep=off"])):
        ran = subprocess.run(["qemu-system-arm", "-M", "lm3s6965evb", "-nographic", "-semihosting", "-kernel", str(binary)] + words,
                             capture_output=True, text=True, timeout=300)
        if ran.returncode == 2:
            return "the clock went back when SysTick began a millisecond with interrupts held off" + how
        if ran.returncode == 3:
            return "a reading of the clock was below the one before it" + how
        if ran.returncode != 0:
            return f"it ended with {ran.returncode}{how}:\n" + ran.stdout + ran.stderr
    return None


# Under `-icount` QEMU's clock is the count of the instructions run, one
# each 2^shift ns, and with `sleep=off` a doze skips to the next tick at
# once: what these programs measure is the same on every computer, as
# fast or slow as it is, and the checks below do not depend on its speed.
# An instruction each 2^5 = 32 ns is an LM3S6965 at the 50 MHz its
# startup.c sets; qemu-cortex-m3 keeps QEMU's 12.5 MHz, 2^7 = 128 ns.
COUNTED = {"qemu-cortex-m3": ["-icount", "shift=7,sleep=off"], "lm3s6965evb": ["-icount", "shift=5,sleep=off"]}

# Short waits on a board, by the board's own clock: 100 sleeps of 100 us,
# a task of `every(300 us)` stopped after 30 ms, three tickers (only the
# board with a header keeps one in whole microseconds), and 1000 sleeps
# of each of five times, none short by the program's own clock.
BEAT = """import tasks
import time
from board import ticker

var calls = 0

function count() {
    calls += 1
}

function enough() {
    tasks.stop()
}

function main() {
    let began = time.now()
    for i in range(100) {
        time.sleep(100 us)
    }
    print("sleeps", time.now() - began)
    let counting = tasks.every(300 us, count)
    let ending = tasks.after(30 ms, enough)
    tasks.run()
    print("calls", calls)
    let beat = ticker(100 us)
    var late = 0
    var work = 0
    for i in range(1000) {
        if beat.wait() != 1 {
            late += 1
        }
        for j in range(20) {
            work += j
        }
    }
    print("late", late)
    let slow = ticker(100 us)
    let made = time.now()
    var told = 0
    var last = made
    for i in range(10) {
        time.sleep(250 us)
        told += slow.ticks()
        last = time.now()
    }
    print("told", told, last - made)
    slow.restart()
    print("restarted", slow.ticks())
    let odd = ticker(2500 ns)
    print(odd, odd.period)
    odd.wait()
    let start = time.now()
    var ticked = 0
    for i in range(100) {
        ticked += odd.wait()
    }
    print("ticked", ticked, time.now() - start)
    let times: list[ms] = [0.1 ms, 1 ms, 1.1 ms, 20 ms, 1000 ms]
    var short = 0
    var count = 0
    for t in times {
        for i in range(1000) {
            let began_one = time.now()
            time.sleep(t)
            if time.now() - began_one < t {
                short += 1
            }
            count += 1
        }
    }
    print("short", short, count)
}

main()
"""


def beat_check(scratch, board):
    """BEAT on `board` under its COUNTED: None, or what is wrong."""
    folder = scratch / f"beat-{board}"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "main.zeno").write_text(BEAT)
    binary, said = built(targets.Program("the beat", folder, "main.zeno"), folder / "built", ["--board", str(BOARDS / board)])
    if binary is None:
        return "it does not build:\n" + said
    ran = subprocess.run(["qemu-system-arm", "-M", "lm3s6965evb", "-nographic", "-semihosting", "-kernel", str(binary)] + COUNTED[board],
                         capture_output=True, text=True, timeout=300)
    printed = ran.stdout
    if ran.returncode != 0:
        return f"it ended with {ran.returncode}:\n" + printed + ran.stderr
    said = {line.split()[0]: line.split()[1:] for line in printed.splitlines() if line.strip()}
    number = lambda word, at=0: float(said[word][at])
    try:
        # A sleep that ends inside a millisecond ends there, and not at the next tick.
        if not 10 <= number("sleeps") < 20:
            return f"100 sleeps of 100 us took {number('sleeps')} ms, and not 10 to 20:\n" + printed
        if number("calls") not in (99, 100):
            return f"a task of every(300 us) was called {number('calls')} times in 30 ms, and not 99 or 100:\n" + printed
        # A sleep asks for its time rounded up to a whole microsecond and
        # one more, which covers what the clock drops below its tick and
        # the rounding of the two readings the program subtracts: the
        # program's own clock never finds one short.
        if said["short"] != ["0", "5000"]:
            return f"{said['short'][0]} of {said['short'][1]} sleeps were short by the program's own clock:\n" + printed
        if not (BOARDS / board / "board.h").exists():
            return None
        # A pass of whole-number work is shorter than a tick: each wait is one.
        if number("late") != 0:
            return f"{number('late')} of 1000 waits of ticker(100 us) came late:\n" + printed
        # The ticker began less than a period before `made` was read, and
        # its last look came less than a period before `last`: the ticks
        # told are the whole periods from `made` to `last`, or one less or
        # one more, however long a reading of the clock takes.
        periods = int(number("told", 1) * 10)
        if number("told") not in (periods - 1, periods, periods + 1):
            return f"ticks() told {number('told')} ticks of 100 us in {number('told', 1)} ms:\n" + printed
        if number("restarted") != 0:
            return "ticks() told a tick right after restart():\n" + printed
        if "Ticker(0.0025 ms) 0.0025 ms" not in printed:
            return "ticker(2500 ns) did not print its period as written:\n" + printed
        # 2500 ns is kept as 3 us: as many ticks as 3 us went by. The 100
        # waits are timed from a reading of the clock after the first to
        # one after the last, so each end is off by the time from a wait's
        # end to that reading, a small part of 100 waits whatever the
        # speed. A tenth either way tells 3 us from 2 (half as many again)
        # and from 4 (a quarter fewer).
        expected = number("ticked", 1) * 1000 / 3
        if abs(number("ticked") - expected) > expected / 10:
            return f"ticker(2500 ns) ticked {number('ticked')} times in {number('ticked', 1)} ms, and not one each 3 us:\n" + printed
    except (KeyError, IndexError, ValueError):
        return "it printed something else:\n" + printed
    return None


# Two examples that keep a beat of 100 us on a ticker, and what each
# must print on the board: what their sums in whole numbers give (the
# converter's voltage, the inverter's three duties, done in Python too),
# which is the same on every machine, and no beat late.
ON_A_BEAT = {
    "examples/loop": "11999 mV, 0 late\n11996 mV, 0 late\n11998 mV, 0 late\n",
    "examples/drive": "28829 25346 3939, 0 late\n29412 10401 3356, 0 late\n29741 3027 13247, 0 late\n",
}


def beat_example_check(scratch, name):
    """An example of ON_A_BEAT on lm3s6965evb under its COUNTED: None, or what is wrong."""
    folder = targets.REPO / name
    program = targets.Program(name, folder, "main.zeno")
    binary, said = built(program, scratch / folder.name, ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "it does not build:\n" + said
    ran = subprocess.run(["qemu-system-arm", "-M", "lm3s6965evb", "-nographic", "-semihosting", "-kernel", str(binary)] + COUNTED["lm3s6965evb"],
                         capture_output=True, text=True, timeout=300)
    if ran.returncode != 0 or ran.stdout != ON_A_BEAT[name]:
        return f"it ended with {ran.returncode} and printed\n{ran.stdout}--- and not\n{ON_A_BEAT[name]}"
    return None


# What the meter's sums (examples/rms) must print on the board, before
# the two lines that time them: the same as `zeno run` prints.
RMS_SUMS = """rms: whole 1066, f32 1066.81
harmonic 1: whole 1499, f32 1500.01
harmonic 3: whole 150, f32 150.04
harmonic 5: whole 59, f32 59.98
harmonic 7: whole 0, f32 0.09
"""


def rms_check(scratch):
    """examples/rms on lm3s6965evb under its COUNTED: None, or what is wrong.

    Under `-icount shift=5` an instruction takes 32 ns, so a microsecond is
    about 31 instructions, on every computer. A cycle of the sums in whole
    numbers is 256 passes (the RMS and three harmonics of 64 samples), each
    a few loads, 64-bit multiplies and adds, and a mask: below 1,000 us is
    about 120 instructions a pass, which one call of the 64-bit division
    (what `% samples` was before a named number was the number, 104.1)
    takes by itself. The same in f32 does each multiply and add in
    software, dozens of instructions each, so it takes more than twice as
    long."""
    folder = targets.REPO / "examples" / "rms"
    program = targets.Program("examples/rms", folder, "main.zeno")
    binary, said = built(program, scratch / "rms", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "it does not build:\n" + said
    ran = subprocess.run(["qemu-system-arm", "-M", "lm3s6965evb", "-nographic", "-semihosting", "-kernel", str(binary)] + COUNTED["lm3s6965evb"],
                         capture_output=True, text=True, timeout=300)
    printed = ran.stdout
    if ran.returncode != 0 or not printed.startswith(RMS_SUMS):
        return f"it ended with {ran.returncode} and printed\n{printed}--- and not, to begin with\n{RMS_SUMS}"
    times = re.fullmatch(r"whole: (\d+) us a cycle \(55480\)\nf32: (\d+) us a cycle \(55536\.8\)\n", printed[len(RMS_SUMS):])
    if times is None:
        return "it printed something else after its sums:\n" + printed
    whole, single = int(times[1]), int(times[2])
    if whole >= 1000:
        return f"a cycle of the sums in whole numbers took {whole} us, and not below 1,000:\n" + printed
    if single <= 2 * whole:
        return f"a cycle in f32 took {single} us, and not more than twice the {whole} us of whole numbers:\n" + printed
    return None


WAVE = targets.REPO / "examples" / "wave"

# What examples/wave prints (decision 113), the same as `zeno run`, before
# the line that says how much of the memory pool its buffers took.
WAVE_SAID = """gain 128: taken
gain 96: taken
gain 300: not taken
gain loud: not taken
table: peak 32767, energy 134209356
mixed: peak 19290, energy 54522416, [0, 1701, 3362, 4940]
"""


def wave_check(scratch):
    """examples/wave on lm3s6965evb: None, or what is wrong. Held: it
    prints what `zeno run` prints; its two buffers of 512 i16 take below
    2,304 bytes of the pool, two bytes a sample and a little for each list
    (a list of int takes 8 bytes an item, 8,192 for one buffer); and its
    table of 256 i16 is 512 bytes of flash, data of its own in the
    program."""
    program = targets.Program("examples/wave", WAVE, "main.zeno")
    binary, said = built(program, scratch / "wave", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    ran = subprocess.run(["qemu-system-arm", "-M", "lm3s6965evb", "-nographic", "-semihosting", "-kernel", str(binary)],
                         capture_output=True, text=True, timeout=300)
    printed = ran.stdout
    if ran.returncode != 0 or not printed.startswith(WAVE_SAID):
        return f"it ended with {ran.returncode} and printed\n{printed}--- and not, to begin with\n{WAVE_SAID}"
    taken = re.fullmatch(r"pool: (\d+) bytes taken\n", printed[len(WAVE_SAID):])
    if taken is None:
        return "it printed something else after its sums:\n" + printed
    if int(taken[1]) >= 2304:
        return f"its two buffers of 512 i16 took {taken[1]} bytes of the pool, and not below 2,304"
    symbols = subprocess.run(["arm-none-eabi-nm", "-S", str(binary)], capture_output=True, text=True).stdout
    tables = [line.split() for line in symbols.splitlines() if re.search(r" zeno_data_\d+$", line)]
    if [int(size, 16) for _, size, _, _ in tables] != [512]:
        return "its one table of 256 i16 should be data of 512 bytes; the program's data are:\n" + "\n".join(map(" ".join, tables))
    return None


WORKLIST = targets.REPO / "examples" / "worklist"

# What examples/worklist prints (decision 114), the same as `zeno run`.
WORKLIST_SAID = """a step failed: -7
a step failed: -7
a step failed: -7
9 steps; done ["charge", "rest", "top up"]; failed ["cell test"]
"""


def worklist_check(scratch):
    """examples/worklist on lm3s6965evb: None, or what is wrong. Held: it
    prints what `zeno run` prints, its task working through a list of jobs
    at the top of the file by functions that were lent it."""
    program = targets.Program("examples/worklist", WORKLIST, "main.zeno")
    binary, said = built(program, scratch / "worklist", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    ran = subprocess.run(["qemu-system-arm", "-M", "lm3s6965evb", "-nographic", "-semihosting", "-kernel", str(binary)],
                         capture_output=True, text=True, timeout=300)
    if ran.returncode != 0 or ran.stdout != WORKLIST_SAID:
        return f"it ended with {ran.returncode} and printed\n{ran.stdout}--- and not\n{WORKLIST_SAID}"
    return None


# What the image's sums (examples/image) must print on the board, before
# the two lines that time them: the same as `zeno run` prints.
IMAGE_SUMS = """image: 4096 bytes, crc32 e362dd00, sha256 decb5595687a9a19fa8d0616a973bdb0bd9b3ee42ec09713ba7a4dd2d8c0cde1
as it came: right
one bit turned over at 1000: crc32 0167c44d, not e362dd00; sha256 wrong
the last 256 bytes missing: 3840 bytes, not 4096; crc32 0642eca5, not e362dd00; sha256 wrong
no memory taken by the sums: true
"""


def image_check(scratch):
    """examples/image on lm3s6965evb under its COUNTED: None, or what is wrong.

    Under `-icount shift=5` an instruction takes 32 ns. The CRC-32 takes
    each byte in two steps of a table of 16, a load, a shift, a mask and
    an exclusive or each; the checks a checked build leaves are of the
    byte's index and of the `>>` of a sum (decision 106): below 4,000 us
    for 4,096 bytes is below 31 instructions a byte. SHA-256 takes the
    4,096 bytes in 64 blocks of 64 rounds, each round some 30 operations
    on 32-bit words, its sums and rotations on 32 bits inside
    `u32.wrap( )`, the words kept in 64: below 15,000 us is below 7,400
    instructions a block, some 115 a round. With `ZENO_NEVER=trap` every
    check left out is a trap again and nothing is worked out on 32 bits,
    so the bounds are 0.44's: 6,000 and 60,000 us."""
    folder = targets.REPO / "examples" / "image"
    program = targets.Program("examples/image", folder, "main.zeno")
    binary, said = built(program, scratch / "image", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "it does not build:\n" + said
    ran = subprocess.run(["qemu-system-arm", "-M", "lm3s6965evb", "-nographic", "-semihosting", "-kernel", str(binary)] + COUNTED["lm3s6965evb"],
                         capture_output=True, text=True, timeout=300)
    printed = ran.stdout
    if ran.returncode != 0 or not printed.startswith(IMAGE_SUMS):
        return f"it ended with {ran.returncode} and printed\n{printed}--- and not, to begin with\n{IMAGE_SUMS}"
    times = re.fullmatch(r"crc32: (\d+) us \(true\)\nsha256: (\d+) us \(true\)\n", printed[len(IMAGE_SUMS):])
    if times is None:
        return "it printed something else after its sums:\n" + printed
    crc, sha = int(times[1]), int(times[2])
    crc_most, sha_most = image_bounds()
    if crc >= crc_most:
        return f"the CRC-32 of 4,096 bytes took {crc} us, and not below {crc_most:,}:\n" + printed
    if sha >= sha_most:
        return f"the SHA-256 of 4,096 bytes took {sha} us, and not below {sha_most:,}:\n" + printed
    return None


def image_bounds():
    """The bounds of `image_check`, in us: the CRC-32's and the SHA-256's."""
    return (6000, 60000) if os.environ.get("ZENO_NEVER") == "trap" else (4000, 15000)


# A loop over a list walks it where it lies when its body cannot change
# the list (105.2): 12,000 bytes in a pool of 32,768 have no room for a
# copy. Each CRC-32 must be zlib's, and the pool as it was.
WALKED = """import memory

function crc_each(data: list[u8]) -> u32 {
    var crc: u32 = 0xFFFFFFFF
    for byte in data {
        crc = crc ^ byte
        for bit in range(0, 8) {
            if crc & 1 == 1 {
                crc = (crc >> 1) ^ 0xEDB88320
            } else {
                crc = crc >> 1
            }
        }
    }
    return crc ^ 0xFFFFFFFF
}

var image: list[u8] = [0] * 12000
for i in range(0, 12000) {
    image[i] = u8.wrap(i * 7 + (i >> 3))
}
let before = memory.pool_taken()
print(f"{crc_each(image):08x}")
print(memory.pool_taken() == before, memory.pool_size())
"""


def walked_check(scratch):
    """WALKED on lm3s6965evb: None, or what is wrong."""
    folder = scratch / "walked"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "main.zeno").write_text(WALKED)
    program = targets.Program("walked", folder, "main.zeno")
    binary, said = built(program, folder, ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "it does not build:\n" + said
    data = bytes((i * 7 + (i >> 3)) & 0xFF for i in range(12000))
    wanted = f"{zlib.crc32(data):08x}\ntrue 32768\n"
    status, printed, errors = on_board(binary, program)
    if status != 0 or printed != wanted:
        return f"it ended with {status} and printed\n{printed}{errors}--- and not\n{wanted}"
    return None


SLIP = targets.REPO / "examples" / "slip"
# What examples/slip prints: the same as `zeno run` prints. Its frame, its
# line and the frame received each take a block of 8,192 bytes of the
# pool of 32,768; a copy of the line, as the walk of a loop took before
# 0.54, is a fourth and does not fit (115).
SLIP_SAID = """a frame of 7000 bytes, crc16 3c3d
on the line: 7059 bytes
received 7000 bytes, the same: true
"""


def slip_check(scratch):
    """examples/slip on lm3s6965evb: None, or what is wrong."""
    program = targets.Program("examples/slip", SLIP, "main.zeno")
    binary, said = built(program, scratch / "slip", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    status, printed, errors = on_board(binary, program)
    if status != 0 or printed != SLIP_SAID:
        return f"it ended with {status} and printed\n{printed}{errors}--- and not\n{SLIP_SAID}"
    return None


BASE64 = targets.REPO / "examples" / "base64"
# What examples/base64 prints: the same as `zeno run` prints. The log,
# its text, the letters kept and their six bits fit the pool of 32,768
# bytes together, each walk of a list walking it where it lies (116).
BASE64_SAID = """a log of 3000 bytes, as text: 4052 letters and breaks
ACVKb5S53gQpTnOYveIILVJ3
back: 3000 bytes, the same: true
"""


def base64_check(scratch):
    """examples/base64 on lm3s6965evb: None, or what is wrong."""
    program = targets.Program("examples/base64", BASE64, "main.zeno")
    binary, said = built(program, scratch / "base64", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    status, printed, errors = on_board(binary, program)
    if status != 0 or printed != BASE64_SAID:
        return f"it ended with {status} and printed\n{printed}{errors}--- and not\n{BASE64_SAID}"
    return None


HEXFILE = targets.REPO / "examples" / "hexfile"
# What examples/hexfile prints: the same as `zeno run` prints. Each record
# type is compared with a `const`, and each digit found by its range (117).
HEXFILE_SAID = """7 lines, 56 bytes from 08000000 to 08000037
start at 08000009, ended: true
the image adds up to E234
a record starts with `:`
byte 12 of the line is no hex digit
the check sum is wrong: it should be E8
there is no record of type 0A
the line is not as long as its count says
address 00000000 is outside the image
"""


def hexfile_check(scratch):
    """examples/hexfile on lm3s6965evb: None, or what is wrong."""
    program = targets.Program("examples/hexfile", HEXFILE, "main.zeno")
    binary, said = built(program, scratch / "hexfile", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    status, printed, errors = on_board(binary, program)
    if status != 0 or printed != HEXFILE_SAID:
        return f"it ended with {status} and printed\n{printed}{errors}--- and not\n{HEXFILE_SAID}"
    return None


PANEL = targets.REPO / "examples" / "panel"
# QEMU's five buttons of the board, by the keys it takes for them.
PANEL_KEYS = {"up": "up", "down": "down", "left": "left", "right": "right", "select": "ctrl"}
# What the panel prints, from the start, for each script: the keys pressed
# once a line has come, and every line it prints. A program looks at its
# buttons as time goes, and takes the edges of a button within 30 ms of
# its last press for bounces, so a press comes at least 50 ms after the
# one before; nothing else waits for a time.
PANEL_SCRIPTS = {
    "seven presses": ([("right",), ("down",), ("left",), ("up",), ("up",), ("right",), ("select",)],
                      ["ready", "U 12.6 V", "at I", "I 3.1 A", "at U", "at L", "L 9", "kept U 12.6 V, I 3.1 A, L 9"]),
    "two keys at once": ([("down", "right")], ["ready", "at I", "I 3.3 A"]),
}


def panel_run(binary, scratch, presses, wanted, picture=None):
    """examples/panel on QEMU with these presses: (what at_end gave, printed, what went wrong)."""
    def key(ask, name, down):
        ask("input-send-event", events=[{"type": "key", "data": {"down": down, "key": {"type": "qcode", "data": PANEL_KEYS[name]}}}])

    def each_line(ask, count):
        if count == 1:
            # QEMU's button lines read low until a button is first let
            # go, and a real button reads high. So once the program says
            # `ready`, each is pressed, which a low line does not change,
            # and let go: an edge that rises, which the program does not
            # count. (QEMU takes no key before the program runs.)
            for name in PANEL_KEYS:
                key(ask, name, True)
                key(ask, name, False)
        if 1 <= count <= len(presses):
            time.sleep(0.05)
            for name in presses[count - 1]:
                key(ask, name, True)
            for name in presses[count - 1]:
                key(ask, name, False)

    at_end = (lambda ask: ask("screendump", filename=str(picture))) if picture else None
    return qemu_until(binary, scratch, [], wanted[-1], each_line=each_line, at_end=at_end)


def panel_check(scratch):
    """examples/panel on lm3s6965evb, its buttons pressed: None, or what is wrong."""
    program = targets.Program("examples/panel", PANEL, "main.zeno")
    binary, said = built(program, scratch / "panel", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    picture = scratch / "panel.ppm"
    for name, (presses, wanted) in PANEL_SCRIPTS.items():
        first = name == "seven presses"
        answer, printed, why = panel_run(binary, scratch, presses, wanted, picture if first else None)
        if why:
            return f"{name}: {why}; it printed:\n{printed}"
        if printed.split("\n")[:len(wanted)] != wanted:
            return f"{name}: it should print:\n" + "\n".join(wanted) + "\nit printed:\n" + printed
        if first:
            if answer is None or "error" in answer:
                return f"QEMU gave no picture of the panel: {answer}"
            rows, why = screen_of(picture)
            if rows is None:
                return why
            for number, (row, want) in enumerate(zip(rows, (PANEL / "screen.expected").read_text().split())):
                if row != want:
                    return f"row {number} of the panel's screen differs:\n  drawn  {row}\n  wanted {want}"
    return None


KNOB = targets.REPO / "examples" / "knob"
# A click of the knob, as QEMU's keys up (the knob's A) and down (its B).
# QEMU's button lines read low until a button is first let go, so here
# the knob rests with both lines low, where the board found them when
# it made the knob: to the right A goes high before B and comes back
# first; to the left B leads. Four changes, a step each, so the first
# change of all is a step as every other is.
KNOB_CLICKS = {"right": [("up", False), ("down", False), ("up", True), ("down", True)],
               "left": [("down", False), ("up", False), ("down", True), ("up", True)]}
# Three clicks to the right, then two to the left: the first setting goes
# up three tenths and back two. The program says each step it takes, and
# each change waits for that line: two changes that reached QEMU with
# nothing between could be one change to the board, which is no step.
KNOB_TURNS = ["right", "right", "right", "left", "left"]
KNOB_WANTED = (["ready"]
               + sum((["turned 1"] * 4 + [shown] for shown in ("U 12.6 V", "U 12.7 V", "U 12.8 V")), [])
               + sum((["turned -1"] * 4 + [shown] for shown in ("U 12.7 V", "U 12.6 V")), []))


def knob_run(binary, scratch, devices, picture):
    """examples/knob on QEMU, turned a change at a time: (what at_end gave, printed, what went wrong)."""
    changes = [change for turn in KNOB_TURNS for change in KNOB_CLICKS[turn]]
    lines = []

    def keys(ask, *pressed):
        ask("input-send-event", events=[{"type": "key", "data": {"down": down, "key": {"type": "qcode", "data": name}}}
                                        for name, down in pressed])

    def each_line(ask, count):
        if count == 0:
            return
        line = lines[count - 1]
        if line == "ready":
            # QEMU lets a button go only once it was pressed, so the
            # knob's two are pressed first: their lines stay low, and
            # the board sees no change. The other three buttons are let
            # go as for the panel.
            keys(ask, ("up", True))
            keys(ask, ("down", True))
            for name in ("left", "right", "ctrl"):
                keys(ask, (name, True))
                keys(ask, (name, False))
        if (line == "ready" or line.startswith("turned")) and changes:
            name, down = changes.pop(0)
            keys(ask, (name, down))

    until = "\n".join(KNOB_WANTED) + "\n"
    return qemu_until(binary, scratch, devices, until, each_line=each_line, heard=lines,
                      at_end=lambda ask: ask("screendump", filename=str(picture)))


def knob_check(scratch):
    """examples/knob on lm3s6965evb, the knob turned: None, or what is wrong."""
    program = targets.Program("examples/knob", KNOB, "main.zeno")
    binary, said = built(program, scratch / "knob", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    picture = scratch / "knob.ppm"
    # As fast as QEMU goes, and at about the chip's speed.
    for speed, devices in (("as fast as QEMU goes", []), ("at the chip's speed", CHIP_SPEED)):
        answer, printed, why = knob_run(binary, scratch, devices, picture)
        if why:
            return f"{speed}: {why}; it printed:\n{printed}"
        if printed.split("\n")[:len(KNOB_WANTED)] != KNOB_WANTED:
            return f"{speed}: it should print:\n" + "\n".join(KNOB_WANTED) + "\nit printed:\n" + printed
        if answer is None or "error" in answer:
            return f"QEMU gave no picture of the panel: {answer}"
        rows, why = screen_of(picture)
        if rows is None:
            return why
        for number, (row, want) in enumerate(zip(rows, (KNOB / "screen.expected").read_text().split())):
            if row != want:
                return f"row {number} of the knob's screen differs:\n  drawn  {row}\n  wanted {want}"
    return None


NET = targets.REPO / "examples" / "net"
# The two ends of examples/net (decision 92.7): this program, at 10.0.0.1,
# and the board, at 10.0.0.2.
NET_HERE = bytes.fromhex("52540012aa01")
NET_BOARD = bytes.fromhex("020000000001")
NET_HERE_IP = bytes([10, 0, 0, 1])
NET_BOARD_IP = bytes([10, 0, 0, 2])
# The sizes of the pings sent: none, one byte, odd, the usual, and the
# most one frame holds.
NET_PINGS = (0, 1, 33, 56, 600, 1472)
NET_ECHOES = 200


def net_sum(data):
    """The Internet checksum of `data`, as the board's `checksum` makes it."""
    if len(data) % 2:
        data += b"\0"
    total = sum(struct.unpack("!%dH" % (len(data) // 2), data))
    while total > 0xFFFF:
        total = (total & 0xFFFF) + (total >> 16)
    return total ^ 0xFFFF


def net_ip(protocol, inside):
    """An IP packet from here to the board round `inside`."""
    header = struct.pack("!BBHHHBBH4s4s", 0x45, 0, 20 + len(inside), 0x1234, 0x4000, 64, protocol, 0, NET_HERE_IP, NET_BOARD_IP)
    return header[:10] + struct.pack("!H", net_sum(header)) + header[12:] + inside


def net_run(binary, devices):
    """examples/net on QEMU's lm3s6965evb, joined to this program by
    QEMU's socket network, each frame after four bytes of its length:
    (what went wrong or None, what it printed)."""
    server = socket.socket()
    server.bind(("127.0.0.1", 0))
    server.listen(1)
    server.settimeout(20)
    qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-semihosting", "-kernel", str(binary),
                             "-serial", "stdio", "-nic", f"socket,connect=127.0.0.1:{server.getsockname()[1]}", *devices],
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    lines, frames = [], []

    def read():
        for line in qemu.stdout:
            lines.append(line.decode(errors="replace").rstrip())

    threading.Thread(target=read, daemon=True).start()
    try:
        connection, _ = server.accept()
    except OSError:
        qemu.kill()
        return "QEMU did not join the network", "\n".join(lines)

    def hear():
        held = b""
        while True:
            try:
                data = connection.recv(4096)
            except OSError:
                return
            if not data:
                return
            held += data
            while len(held) >= 4 and len(held) >= 4 + struct.unpack("!I", held[:4])[0]:
                length = struct.unpack("!I", held[:4])[0]
                frames.append(held[4:4 + length])
                held = held[4 + length:]

    threading.Thread(target=hear, daemon=True).start()

    def send(frame):
        frame = frame + b"\0" * max(0, 60 - len(frame))
        connection.sendall(struct.pack("!I", len(frame)) + frame)

    def heard(test, seconds=10):
        end = time.time() + seconds
        while time.time() < end:
            for frame in list(frames):
                if test(frame):
                    return frame
            time.sleep(0.005)
        return None

    def frame(kind, inside, to=NET_BOARD):
        return to + NET_HERE + struct.pack("!H", kind) + inside

    try:
        end = time.time() + 30
        while "ready" not in lines and time.time() < end:
            time.sleep(0.01)
        if "ready" not in lines:
            return "it never said `ready`", "\n".join(lines)
        arp = lambda operation, mac, ip, other_mac, other_ip: struct.pack("!HHBBH6s4s6s4s", 1, 0x0800, 6, 4, operation, mac, ip, other_mac, other_ip)
        send(frame(0x0806, arp(1, NET_HERE, NET_HERE_IP, b"\0" * 6, NET_BOARD_IP), to=b"\xff" * 6))
        wanted = NET_HERE + NET_BOARD + struct.pack("!H", 0x0806) + arp(2, NET_BOARD, NET_BOARD_IP, NET_HERE, NET_HERE_IP)
        if heard(lambda got: got[:len(wanted)] == wanted) is None:
            return "no answer to ARP", "\n".join(lines)
        for size in NET_PINGS:
            data = bytes((7 * at + size) % 256 for at in range(size))
            echo = struct.pack("!BBHHH", 8, 0, 0, 0xBEEF, size) + data
            echo = echo[:2] + struct.pack("!H", net_sum(echo)) + echo[4:]
            send(frame(0x0800, net_ip(1, echo)))
            back = heard(lambda got: got[12:14] == b"\x08\x00" and got[23] == 1 and got[34] == 0 and got[38:42] == struct.pack("!HH", 0xBEEF, size))
            if back is None:
                return f"no answer to a ping of {size} bytes", "\n".join(lines)
            if back[:6] != NET_HERE or back[42:42 + size] != data or net_sum(back[14:34]) != 0 or net_sum(back[34:42 + size]) != 0:
                return f"the answer to a ping of {size} bytes is wrong: {back.hex()}", "\n".join(lines)
        # Under `-icount align` the board runs up to 3 ms ahead of the
        # clock and then waits: frames are sent further apart there.
        gap = 0.02 if devices else 0.002
        for number in range(NET_ECHOES):
            send(frame(0x0800, net_ip(17, struct.pack("!HHHH", 40000 + number, 7, 8 + len(b"hello %d" % number), 0) + b"hello %d" % number)))
            time.sleep(gap)
        is_echo = lambda got: got[12:14] == b"\x08\x00" and got[23] == 17 and got[34:36] == b"\x00\x07"
        heard(lambda got: is_echo(got) and got[36:38] == struct.pack("!H", 40000 + NET_ECHOES - 1))
        echoes = [got for got in list(frames) if is_echo(got)]
        if len(echoes) != NET_ECHOES:
            return f"{len(echoes)} of {NET_ECHOES} UDP echoes came back", "\n".join(lines)
        for number, echo in enumerate(echoes):
            said = b"hello %d" % number
            if echo[42:42 + len(said)] != said or echo[:6] != NET_HERE:
                return f"UDP echo {number} is wrong: {echo.hex()}", "\n".join(lines)
        # The broadcast, once a second: the last says how many it answered.
        said = "up %d" % (1 + len(NET_PINGS) + NET_ECHOES)
        is_beacon = lambda got: got[:6] == b"\xff" * 6 and got[23] == 17 and got[36:38] == struct.pack("!H", 5000)
        beacon = heard(lambda got: is_beacon(got) and got[42:14 + struct.unpack("!H", got[16:18])[0]] == said.encode(), seconds=5)
        if beacon is None:
            return f"no broadcast says `{said}`", "\n".join(lines)
        if beacon[6:12] != NET_BOARD or net_sum(beacon[14:34]) != 0:
            return f"the broadcast is wrong: {beacon.hex()}", "\n".join(lines)
        return None, "\n".join(lines)
    finally:
        qemu.kill()
        qemu.wait()
        server.close()


def net_check(scratch):
    """examples/net on lm3s6965evb, on a network: None, or what is wrong."""
    program = targets.Program("examples/net", NET, "main.zeno")
    binary, said = built(program, scratch / "net", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    for speed, devices in (("as fast as QEMU goes", []), ("at the chip's speed", CHIP_SPEED)):
        why, printed = net_run(binary, devices)
        if why:
            return f"{speed}: {why}; it printed:\n{printed}"
    return None


MODBUS_TCP = targets.REPO / "examples" / "modbus_tcp"
# examples/modbus_tcp (decision 93.3) is called by this computer's own
# TCP, an ordinary socket, through QEMU's user network: QEMU passes a port
# of 127.0.0.1 here to port 502 of the board at 10.0.2.15.
TCP_ROUNDS = 500
TCP_CALLERS = 30
TCP_MANY = 300     # requests in one send, 3,600 bytes: past the board's window


def user_network():
    """Whether this QEMU has a user network (`-nic user`)."""
    done = subprocess.run(["qemu-system-arm", "-M", "lm3s6965evb", "-netdev", "help"], capture_output=True, text=True)
    return re.search(r"^user$", done.stdout + done.stderr, re.MULTILINE) is not None


def tcp_run(binary, devices):
    """examples/modbus_tcp on QEMU, called by TCP: (None, printed) when
    every step answers as wanted, or (what is wrong, printed)."""
    probe = socket.socket()
    probe.bind(("127.0.0.1", 0))
    port = probe.getsockname()[1]
    probe.close()
    qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-monitor", "none", "-semihosting",
                             "-kernel", str(binary), "-serial", "stdio",
                             "-nic", f"user,hostfwd=tcp:127.0.0.1:{port}-10.0.2.15:502", *devices],
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    lines = []

    def read():
        for line in qemu.stdout:
            lines.append(line.decode(errors="replace").rstrip())

    threading.Thread(target=read, daemon=True).start()
    printed = lambda: "\n".join(line for line in lines if not line.startswith(("Timer", "Warning")))
    sockets = []

    def call():
        caller = socket.create_connection(("127.0.0.1", port), timeout=10)
        caller.settimeout(10)
        sockets.append(caller)
        return caller

    def take(caller, count):
        got = b""
        while len(got) < count:
            more = caller.recv(count - len(got))
            if not more:
                break
            got += more
        return got

    def read_registers(tid, first, count):
        return struct.pack("!HHHBBHH", tid, 0, 6, 1, 3, first, count)

    def write_register(tid, at, value):
        return struct.pack("!HHHBBHH", tid, 0, 6, 1, 6, at, value)

    def answer(tid, *values):
        return struct.pack("!HHHBBB", tid, 0, 3 + 2 * len(values), 1, 3, 2 * len(values)) + b"".join(struct.pack("!H", v) for v in values)

    try:
        end = time.time() + 20
        while "ready" not in lines and time.time() < end:
            time.sleep(0.01)
        if "ready" not in lines:
            return "it did not print `ready`", printed()
        time.sleep(0.3)
        a = call()
        a.sendall(write_register(1, 3, 0xBEEF))
        if take(a, 12) != write_register(1, 3, 0xBEEF):
            return "a register written: not the request back", printed()
        a.sendall(read_registers(2, 3, 2))
        if take(a, 13) != answer(2, 0xBEEF, 0):
            return "a register read back: another answer", printed()
        a.sendall(read_registers(3, 10, 9))
        if take(a, 9) != struct.pack("!HHHBBB", 3, 0, 3, 1, 0x83, 2):
            return "a read past the end: not refused", printed()
        a.sendall(struct.pack("!HHHBBHH", 4, 0, 6, 1, 4, 0, 1))
        if take(a, 9) != struct.pack("!HHHBBB", 4, 0, 3, 1, 0x84, 1):
            return "an unknown function: not refused", printed()
        a.sendall(read_registers(5, 1, 1) + read_registers(6, 3, 1))
        if take(a, 22) != answer(5, 0) + answer(6, 0xBEEF):
            return "two requests in one send: other answers", printed()
        a.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        whole = read_registers(7, 3, 1)
        a.sendall(whole[:5])
        time.sleep(0.3)
        a.sendall(whole[5:])
        if take(a, 11) != answer(7, 0xBEEF):
            return "a request in two parts: another answer", printed()
        b = call()
        b.sendall(write_register(8, 4, 7))
        if take(b, 12) != write_register(8, 4, 7):
            return "a second caller: not its request back", printed()
        a.sendall(read_registers(9, 4, 1))
        if take(a, 11) != answer(9, 7):
            return "the first caller does not see what the second wrote", printed()
        for n in range(TCP_ROUNDS):
            a.sendall(write_register(100 + n, 5, n))
            b.sendall(read_registers(1000 + n, 5, 1))
            if take(a, 12) != write_register(100 + n, 5, n) or take(b, 11)[:8] != struct.pack("!HHHBB", 1000 + n, 0, 5, 1, 3):
                return f"two callers at once: round {n} of {TCP_ROUNDS} answered wrong", printed()
        # Many requests in one send from each of two callers: the board
        # keeps one answer at a time and takes what fits its window, and
        # every answer comes, in order (decision 101.2).
        many = TCP_MANY
        a.sendall(b"".join(read_registers(n, 5, 1) for n in range(many)))
        b.sendall(b"".join(read_registers(n, 5, 1) for n in range(many)))
        for caller in (a, b):
            if take(caller, 11 * many) != b"".join(answer(n, TCP_ROUNDS - 1) for n in range(many)):
                return f"{many} requests in one send from each of two callers: other answers", printed()
        a.close()
        b.close()
        time.sleep(0.3)
        for n in range(TCP_CALLERS):
            c = call()
            c.sendall(read_registers(n, 5, 1))
            if take(c, 11) != answer(n, TCP_ROUNDS - 1):
                return f"callers one after another: caller {n + 1} of {TCP_CALLERS} answered wrong", printed()
            c.close()
            time.sleep(0.05)
        time.sleep(0.5)
        c = call()
        c.sendall(read_registers(1, 0, 1))
        up = take(c, 11)
        if len(up) != 11 or struct.unpack("!H", up[9:])[0] < 1:
            return f"register 0 does not count the seconds: {up.hex()}", printed()
        return None, printed()
    except OSError as error:
        return f"stopped: {error!r}", printed()
    finally:
        for caller in sockets:
            caller.close()
        qemu.kill()
        qemu.wait()


def tcp_check(scratch):
    """examples/modbus_tcp on lm3s6965evb, called by TCP: None, or what is wrong."""
    program = targets.Program("examples/modbus_tcp", MODBUS_TCP, "main.zeno")
    binary, said = built(program, scratch / "modbus_tcp", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    for speed, devices in (("as fast as QEMU goes", []), ("at the chip's speed", CHIP_SPEED)):
        why, printed = tcp_run(binary, devices)
        if why:
            return f"{speed}: {why}; it printed:\n{printed}"
    return None


DHCP = targets.REPO / "examples" / "dhcp"
DHCP_SAYS = "I am 10.0.2.15 for 86400 s, by 10.0.2.2"
DHCP_ECHOES = 50


def dhcp_run(binary, devices):
    """examples/dhcp on QEMU behind QEMU's own network, whose DHCP server
    gives 10.0.2.15: (None, printed) when the board says who it is and
    then echoes UDP at that address, or (what is wrong, printed)."""
    probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    probe.bind(("127.0.0.1", 0))
    port = probe.getsockname()[1]
    probe.close()
    qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-monitor", "none", "-semihosting",
                             "-kernel", str(binary), "-serial", "stdio",
                             "-nic", f"user,hostfwd=udp:127.0.0.1:{port}-10.0.2.15:7", *devices],
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    lines = []

    def read():
        for line in qemu.stdout:
            lines.append(line.decode(errors="replace").rstrip())

    threading.Thread(target=read, daemon=True).start()
    printed = lambda: "\n".join(line for line in lines if not line.startswith(("Timer", "Warning")))
    echo = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    echo.settimeout(1)
    try:
        end = time.time() + 30
        while not any(line.startswith("I am") for line in lines) and time.time() < end and qemu.poll() is None:
            time.sleep(0.02)
        said = [line for line in lines if line.startswith("I am")]
        if said != [DHCP_SAYS]:
            return f"it did not say \"{DHCP_SAYS}\"", printed()
        for n in range(DHCP_ECHOES):
            text = b"echo %d " % n + bytes(n)
            echo.sendto(text, ("127.0.0.1", port))
            try:
                back = echo.recv(2000)
            except socket.timeout:
                return f"UDP echo {n + 1} of {DHCP_ECHOES}: nothing came back", printed()
            if back != text:
                return f"UDP echo {n + 1} of {DHCP_ECHOES}: other bytes came back", printed()
        return None, printed()
    except OSError as error:
        return f"stopped: {error!r}", printed()
    finally:
        echo.close()
        qemu.kill()
        qemu.wait()


def dhcp_check(scratch):
    """examples/dhcp on lm3s6965evb behind QEMU's user network: None, or what is wrong."""
    program = targets.Program("examples/dhcp", DHCP, "main.zeno")
    binary, said = built(program, scratch / "dhcp", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    for speed, devices in (("as fast as QEMU goes", []), ("at the chip's speed", CHIP_SPEED)):
        why, printed = dhcp_run(binary, devices)
        if why:
            return f"{speed}: {why}; it printed:\n{printed}"
    return None


HTTP_GET = targets.REPO / "examples" / "http_get"
HTTP_CALLS = 25
# The call this computer's server takes and never answers: the board
# must give it up and print "n: no call".
HTTP_SILENT = 13
# The most of an answer's body examples/http_get prints.
HTTP_SHOWN = 200


def http_port():
    """The port examples/http_get calls on 10.0.2.2, as its main.zeno says."""
    found = re.search(r"^let port: u16 = (\d+)$", (HTTP_GET / "main.zeno").read_text(), re.MULTILINE)
    return int(found.group(1))


def http_body(n):
    """What this computer's server answers to the board's n-th GET: every
    fifth answer is 600 bytes longer."""
    return b"ok %d %d" % (n, 2 * (n * 37 % 5000)) + (b" " + b"x" * 600 if n % 5 == 0 else b"")


def http_serve(server):
    """This computer's end of examples/http_get: answers each GET on
    `server` until it is closed, but for the call HTTP_SILENT, which it
    holds open and never answers."""
    held = []
    while True:
        try:
            call, _ = server.accept()
        except OSError:
            return
        call.settimeout(5)
        got = b""
        try:
            while b"\r\n\r\n" not in got:
                more = call.recv(2000)
                if not more:
                    break
                got += more
            found = re.match(rb"GET /reading\?n=(\d+)&mv=(\d+) HTTP/1.0\r\nHost: 10.0.2.2\r\n\r\n$", got)
            if found and int(found.group(1)) == HTTP_SILENT:
                held.append(call)
                continue
            if found:
                body = http_body(int(found.group(1)))
                call.sendall(b"HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\nContent-Length: %d\r\n\r\n" % len(body) + body)
            else:
                call.sendall(b"HTTP/1.0 400 Bad Request\r\n\r\nwhat")
        except OSError:
            pass
        call.close()


def http_run(binary, devices):
    """examples/http_get on QEMU behind QEMU's user network, calling this
    computer's server at 10.0.2.2: (None, printed) when HTTP_CALLS
    answers are printed as wanted, or (what is wrong, printed)."""
    qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-monitor", "none", "-semihosting",
                             "-kernel", str(binary), "-serial", "stdio", "-nic", "user", *devices],
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    lines = []

    def read():
        for line in qemu.stdout:
            lines.append(line.decode(errors="replace").rstrip())

    threading.Thread(target=read, daemon=True).start()
    printed = lambda: "\n".join(line[:120] for line in lines if not line.startswith(("Timer", "Warning")))
    said = lambda: [line for line in lines if re.match(r"\d+: ", line)]
    try:
        end = time.time() + 60
        while len(said()) < HTTP_CALLS and time.time() < end and qemu.poll() is None:
            time.sleep(0.05)
        for n, line in enumerate(said()[:HTTP_CALLS], 1):
            wanted = f"{n}: no call" if n == HTTP_SILENT else f"{n}: 200 " + http_body(n)[:HTTP_SHOWN].decode()
            if line != wanted:
                return f"call {n} of {HTTP_CALLS}: it printed {line[:80]!r}, not {wanted[:80]!r}", printed()
        if len(said()) < HTTP_CALLS:
            return f"{len(said())} of {HTTP_CALLS} calls answered", printed()
        return None, printed()
    finally:
        qemu.kill()
        qemu.wait()


PAGE = targets.REPO / "examples" / "page"
PAGE_CALLS = 200
PAGE_MIXED = 100     # callers of tools/page_callers.py
PAGE_POOL = []       # how much of the pool they made the board cut
PAGE_POOL_MOST = 24 * 1024   # what docs/page.md argues the page ever needs of its pool, any page
PAGE_BIG = 8000             # a page of this many bytes is served in the default pool too
PAGE_BIG_PATIENCE = 180    # seconds a caller has for it: through a window of 64 bytes that shuts, it is slow
PAGE_STACK = 8192            # the page's stack (docs/page.md): its deepest was 2,632


def page_run(binary, devices):
    """examples/page on QEMU behind QEMU's user network, called by this
    computer's HTTP: (None, printed) when every answer is as wanted, or
    (what is wrong, printed)."""
    import http.client
    probe = socket.socket()
    probe.bind(("127.0.0.1", 0))
    port = probe.getsockname()[1]
    probe.close()
    qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-monitor", "none", "-semihosting",
                             "-kernel", str(binary), "-serial", "stdio",
                             "-nic", f"user,hostfwd=tcp:127.0.0.1:{port}-10.0.2.15:80", *devices],
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    lines = []

    def read():
        for line in qemu.stdout:
            lines.append(line.decode(errors="replace").rstrip())

    threading.Thread(target=read, daemon=True).start()
    printed = lambda: "\n".join(line for line in lines if not line.startswith(("Timer", "Warning")))

    def ask(method, path, body=None, headers={}):
        call = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
        try:
            call.request(method, path, body=body, headers=headers)
            answer = call.getresponse()
            return answer.status, answer.getheader("Content-Type"), answer.getheader("Connection"), json.loads(answer.read())
        finally:
            call.close()

    try:
        end = time.time() + 20
        while "ready" not in lines and time.time() < end:
            time.sleep(0.01)
        if "ready" not in lines:
            return "it did not print `ready`", printed()
        time.sleep(0.3)
        status, kind, closes, first = ask("GET", "/status")
        if (status, kind, closes) != (200, "application/json", "close") or first.get("name") != 'bench "A"' or first.get("warmth") != 36.5:
            return f"the status: {status} {kind} {closes} {first}", printed()
        status, _, _, said = ask("POST", "/wanted", json.dumps({"setpoint": 11500, "colour": "red"}))
        if status != 200 or said.get("setpoint") != 11500:
            return f"a setpoint wanted: {status} {said}", printed()
        status, _, _, said = ask("GET", "/status")
        if said.get("setpoint") != 11500:
            return f"the setpoint wanted is not kept: {said}", printed()
        status, _, _, said = ask("POST", "/wanted", json.dumps({"setpoint": "x"}))
        wanted = {"error": "`setpoint` of http.Wanted should be an int, and the JSON has text"}
        if (status, said) != (400, wanted):
            return f"a setpoint that is text: {status} {said}, not 400 {wanted}", printed()
        status, _, _, said = ask("POST", "/wanted", "hello")
        if status != 400:
            return f"not JSON: {status} {said}", printed()
        status, _, _, said = ask("POST", "/wanted", json.dumps({"setpoint": 99500}))
        if status != 422:
            return f"a setpoint too high: {status} {said}", printed()
        status, _, _, said = ask("GET", "/nothing")
        if status != 404:
            return f"no such page: {status} {said}", printed()
        # The page itself, in segments: its bytes are page.html's.
        call = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
        try:
            call.request("GET", "/")
            answer = call.getresponse()
            kind, body = answer.getheader("Content-Type"), answer.read()
        finally:
            call.close()
        page = (PAGE / "page.html").read_bytes()
        if (answer.status, kind, body) != (200, "text/html; charset=utf-8", page):
            return f"the page: {answer.status} {kind}, {len(body)} bytes, not page.html's {len(page)}", printed()
        raw = socket.create_connection(("127.0.0.1", port), timeout=10)
        try:
            raw.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            raw.sendall(b"GET /status HTTP/1.1\r\nHost: board\r\nX-Long: " + b"x" * 300)
            time.sleep(0.3)
            raw.sendall(b"x" * 300 + b"\r\n\r\n")
            got = b""
            while True:
                more = raw.recv(4096)
                if not more:
                    break
                got += more
        finally:
            raw.close()
        if not got.startswith(b"HTTP/1.1 200 OK\r\n"):
            return f"a head in two segments: {got[:80]!r}", printed()
        try:
            ask("GET", "/status", headers={"X-Long": "x" * 1600})
            return "a request longer than the board takes: answered", printed()
        except (OSError, http.client.HTTPException):
            pass
        status, _, _, said = ask("GET", "/status")
        if status != 200:
            return f"after a request longer than the board takes: {status} {said}", printed()
        # Two callers that open and never finish a request hold both
        # places: a third is turned away, until the board resets the two
        # five seconds after their opening.
        held = [socket.create_connection(("127.0.0.1", port), timeout=10) for _ in range(2)]
        try:
            held[0].sendall(b"GET /sta")
            time.sleep(1)
            try:
                status, _, _, said = ask("GET", "/status")
                return f"two callers that say nothing, then a third: answered {status}", printed()
            except (OSError, http.client.HTTPException):
                pass
            time.sleep(6)
            for one in held:
                try:
                    if one.recv(4096):
                        return "a caller that said nothing was answered", printed()
                except OSError:
                    pass
            status, _, _, said = ask("GET", "/status")
            if status != 200:
                return f"after two callers that said nothing: {status} {said}", printed()
        finally:
            for one in held:
                one.close()
        for n in range(PAGE_CALLS):
            status, _, _, said = ask("GET", "/status")
            if status != 200 or said.get("setpoint") != 11500:
                return f"calls one after another: call {n + 1} of {PAGE_CALLS}: {status} {said}", printed()
        return None, printed()
    except (OSError, http.client.HTTPException, ValueError) as error:
        return f"stopped: {error!r}", printed()
    finally:
        qemu.kill()
        qemu.wait()


def page_check(scratch):
    """examples/page on lm3s6965evb, called by HTTP: None, or what is wrong."""
    program = targets.Program("examples/page", PAGE, "main.zeno")
    binary, said = built(program, scratch / "page", ["--board", str(BOARDS / "lm3s6965evb"), "--stack", str(PAGE_STACK)])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    for speed, devices in (("as fast as QEMU goes", []), ("at the chip's speed", CHIP_SPEED)):
        why, printed = page_run(binary, devices)
        if why:
            return f"{speed}: {why}; it printed:\n{printed}"
    # Callers that make TCP hard (tools/page_callers.py), with a fixed seed.
    problems, cut, printed = page_callers.run(binary, (PAGE / "page.html").read_bytes(), PAGE_MIXED, 5)
    if problems:
        return f"{PAGE_MIXED} callers that make TCP hard: " + "; ".join(problems[:5]) + f"; it printed:\n{printed}"
    if cut is None or cut > PAGE_POOL_MOST:
        return f"{PAGE_MIXED} callers that make TCP hard made the board cut {cut} bytes of its pool, more than the {PAGE_POOL_MOST} docs/page.md argues"
    PAGE_POOL.append(cut)
    # The page is sent from its table (decision 101.1), so a bigger one
    # costs the pool nothing: the same with a page of PAGE_BIG bytes,
    # made here and not kept, in the default pool.
    copy = scratch / "page-big"
    shutil.rmtree(copy, ignore_errors=True)
    shutil.copytree(PAGE, copy / "page")
    shutil.copytree(NET, copy / "net")
    page = (PAGE / "page.html").read_bytes()
    filler = PAGE_BIG - len(page) - len(b"<!--  -->\n")
    big = page + b"<!-- " + b"x" * filler + b" -->\n"
    (copy / "page" / "page.html").write_bytes(big)
    program = targets.Program("examples/page", copy / "page", "main.zeno")
    binary, said = built(program, scratch / "page-big-built", ["--board", str(BOARDS / "lm3s6965evb"), "--stack", str(PAGE_STACK)])
    if binary is None:
        return f"a page of {PAGE_BIG} bytes: `zeno build --board` refused it:\n" + said
    problems, cut, printed = page_callers.run(binary, big, PAGE_MIXED, 5, patience=PAGE_BIG_PATIENCE)
    if problems:
        return f"a page of {PAGE_BIG} bytes, {PAGE_MIXED} callers that make TCP hard: " + "; ".join(problems[:5]) + f"; it printed:\n{printed}"
    if cut is None or cut > PAGE_POOL_MOST:
        return f"a page of {PAGE_BIG} bytes: {PAGE_MIXED} callers made the board cut {cut} bytes of its pool, more than the {PAGE_POOL_MOST} docs/page.md argues"
    PAGE_POOL.append(cut)
    return None


def http_check(scratch):
    """examples/http_get on lm3s6965evb, calling this computer: None, or
    what is wrong; False when the port is taken and the check is left out."""
    program = targets.Program("examples/http_get", HTTP_GET, "main.zeno")
    binary, said = built(program, scratch / "http_get", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    server = socket.socket()
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    try:
        server.bind(("127.0.0.1", http_port()))
    except OSError:
        server.close()
        return False
    server.listen(8)
    threading.Thread(target=http_serve, args=(server,), daemon=True).start()
    try:
        for speed, devices in (("as fast as QEMU goes", []), ("at the chip's speed", CHIP_SPEED)):
            why, printed = http_run(binary, devices)
            if why:
                return f"{speed}: {why}; it printed:\n{printed}"
    finally:
        server.close()
    return None


MQTT = targets.REPO / "examples" / "mqtt"
MQTT_POOL = []              # how much of the pool the board cut, as fast as QEMU goes and at the chip's speed
MQTT_POOL_MOST = 16 * 1024  # what docs/mqtt.md argues the program ever needs of its pool


def mqtt_check(scratch):
    """examples/mqtt on lm3s6965evb, its whole network made by
    tools/broker.py by frames: None, or what is wrong."""
    program = targets.Program("examples/mqtt", MQTT, "main.zeno")
    binary, said = built(program, scratch / "mqtt", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    for speed, devices in (("as fast as QEMU goes", []), ("at the chip's speed", CHIP_SPEED)):
        problems, cut, printed = broker.run(binary, devices)
        if problems:
            return f"{speed}: " + "; ".join(problems[:5]) + f"; it printed:\n{printed[-2000:]}"
        if cut is None or cut > MQTT_POOL_MOST:
            return f"{speed}: the board cut {cut} bytes of its pool, more than the {MQTT_POOL_MOST} docs/mqtt.md argues"
        MQTT_POOL.append(cut)
    return None


SUPPLY = targets.REPO / "examples" / "scpi"
SUPPLY_POOL = []              # how much of the pool the board cut, as fast as QEMU goes and at the chip's speed
SUPPLY_POOL_MOST = 28 * 1024  # what docs/scpi.md argues the program ever needs of its pool
SUPPLY_ROUNDS = 500           # lines of five commands, each answer held to Python's own


def supply_check(scratch):
    """examples/scpi on lm3s6965evb, told in SCPI by a TCP of this
    computer and on its serial port: None, or what is wrong."""
    program = targets.Program("examples/scpi", SUPPLY, "main.zeno")
    binary, said = built(program, scratch / "scpi", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    for speed, devices in (("as fast as QEMU goes", []), ("at the chip's speed", CHIP_SPEED)):
        problems, cut, printed = supply.run(binary, devices, SUPPLY_ROUNDS)
        if problems:
            return f"{speed}: " + "; ".join(problems[:5]) + f"; it printed:\n{printed[-2000:]}"
        if cut is None or cut > SUPPLY_POOL_MOST:
            return f"{speed}: the board cut {cut} bytes of its pool, more than the {SUPPLY_POOL_MOST} docs/scpi.md argues"
        SUPPLY_POOL.append(cut)
    return None


GUARD = targets.REPO / "examples" / "guard"
# What examples/guard prints in its four lives (decision 88.4), with the
# reports of its work left out: two begun in order, two by the watchdog.
GUARD_LIVES = ["life 1: started in order", "the work hangs",
               "life 2: the watchdog started me, 1 so far; the pump stays off", "restarting in order",
               "life 3: started in order", "the work hangs",
               "life 4: the watchdog started me, 2 so far; the pump stays off", "stopped in order", "done"]
# What is sent on UART1 once a life has reported its work twice.
GUARD_COMMANDS = [b"h", b"r", b"h", b"s"]


def guard_check(scratch):
    """examples/guard on lm3s6965evb: None, or what is wrong. Each life
    is sent its command once it has reported its work twice. Held: the
    four lives, two begun by the watchdog, and each bite after 400 ms
    with no feed and not before: the last feed was at most 100 ms before
    the work hung, so at least 300 ms after it, by the clock here."""
    program = targets.Program("examples/guard", GUARD, "main.zeno")
    binary, said = built(program, scratch / "guard", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    path = scratch / "guard.sock"
    if path.exists():
        path.unlink()
    server = socket.socket(socket.AF_UNIX)
    server.bind(str(path))
    server.listen(1)
    talk = []
    taker = threading.Thread(target=lambda: talk.append(server.accept()[0]), daemon=True)
    taker.start()
    said_file = open(scratch / "qemu-said.txt", "wb")
    qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-monitor", "none", "-semihosting",
                             "-kernel", str(binary), "-serial", "stdio", "-serial", f"unix:{path}"],
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=said_file)
    lines, printed, rest = [], "", b""
    try:
        os.set_blocking(qemu.stdout.fileno(), False)
        start, reports, sent = time.time(), 0, 0
        while "done" not in [line for _, line in lines]:
            ended = qemu.poll() is not None
            if time.time() - start > LONGEST_ON_BOARD:
                return f"the program did not print `done` in {LONGEST_ON_BOARD} s; it printed:\n" + printed
            # What it printed before QEMU ended is read first.
            more = qemu.stdout.read()
            if not more:
                if ended:
                    return f"the program did not print `done` before QEMU ended with {qemu.returncode}; it printed:\n" + printed
                time.sleep(0.01)
                continue
            rest += more
            printed += more.decode(errors="replace").replace("\r", "")
            while b"\n" in rest:
                line, rest = rest.split(b"\n", 1)
                line = line.decode(errors="replace").replace("\r", "")
                if line.endswith("quarter seconds of work"):
                    reports += 1
                    if reports == 2 and sent < len(GUARD_COMMANDS) and talk:
                        talk[0].sendall(GUARD_COMMANDS[sent])
                        sent += 1
                    continue
                if line.startswith("life "):
                    reports = 0
                lines.append((time.time(), line))
    finally:
        qemu.kill()
        qemu.wait()
        said_file.close()
        server.close()
    got = [line for _, line in lines]
    if got != GUARD_LIVES:
        return "it should print:\n" + "\n".join(GUARD_LIVES) + "\nit printed:\n" + printed
    for at in (1, 5):
        bit = lines[at + 1][0] - lines[at][0]
        if bit < 0.3:
            return f"the watchdog bit {bit:.2f} s after the work hung, before its 400 ms could have passed"
    return None


def update_image():
    """The image the sender sends: a header (magic, version 1.2, kind 1,
    length, CRC-32 of what follows) and 5,000 bytes, in blocks of 128,
    the last filled out with 0x1A as XMODEM fills it."""
    payload = bytes((n * 37 + n // 251) & 0xFF for n in range(UPDATE_SIZE))
    check = zlib.crc32(payload)
    image = struct.pack("<IHHII", 0x5A494D47, 0x0102, 1, UPDATE_SIZE, check) + payload
    blocks = [image[at:at + 128] for at in range(0, len(image), 128)]
    blocks[-1] += b"\x1a" * (128 - len(blocks[-1]))
    return check, blocks


def update_frame(number, data, spoil=False):
    """A block as XMODEM with CRC sends it."""
    crc = binascii.crc_hqx(data, 0)
    if spoil:
        data = data[:5] + bytes([data[5] ^ 0x40]) + data[6:]
    return bytes([1, number & 0xFF, 255 - (number & 0xFF)]) + data + struct.pack(">H", crc)


def update_send(server, blocks, sent, log):
    """The sender on UART1's socket. The first life asks with `C` and is
    sent every block, with the faults; the second asks again, and is told
    with CAN that there is nothing more."""
    talk, _ = server.accept()

    def answer():
        got = talk.recv(1)
        return got[0] if got else None

    log.append(("first ask", answer()))
    for number, data in enumerate(blocks, 1):
        for fault in UPDATE_FAULTS.get(number, []):
            if fault == "late":
                log.append((number, "late", answer()))
            elif fault == "broken":
                talk.sendall(update_frame(number, data, spoil=True))
                log.append((number, "broken", answer()))
            elif fault == "half":
                talk.sendall(update_frame(number, data)[:60])
                log.append((number, "half", answer()))
            elif fault == "number":
                frame = update_frame(number, data)
                talk.sendall(frame[:2] + bytes([frame[2] ^ 1]) + frame[3:])
                log.append((number, "number", answer()))
            elif fault == "lost":
                talk.sendall(update_frame(number, data))
                log.append((number, "ACK lost", answer()))
            sent["again"] += 1
        talk.sendall(update_frame(number, data))
        log.append((number, "sent", answer()))
        sent["blocks"] += 1
    talk.sendall(bytes([4]))
    log.append(("EOT", answer()))
    log.append(("second life asks", answer()))
    talk.sendall(bytes([0x18]))
    while talk.recv(64):
        pass


def update_check(scratch):
    """examples/update on lm3s6965evb (decision 87.4): None, or what is
    wrong. Held: the first life receives the update over UART1 with the
    sender's faults, keeps it in a 24C256 on I2C bus 0, notes it in the
    board's storage and restarts; the second reads the note, prints what
    it holds, asks for another update and is told there is none. The
    file of the chip holds the image, and nothing after it is touched."""
    program = targets.Program("examples/update", UPDATE, "main.zeno")
    binary, said = built(program, scratch / "update", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    path = scratch / "update.sock"
    if path.exists():
        path.unlink()
    chip = scratch / "update-chip.bin"
    chip.write_bytes(b"\xff" * 32768)
    check, blocks = update_image()
    server = socket.socket(socket.AF_UNIX)
    server.bind(str(path))
    server.listen(1)
    sent, log = {"blocks": 0, "again": 0}, []
    sender = threading.Thread(target=update_send, args=(server, blocks, sent, log), daemon=True)
    sender.start()
    devices = ["-serial", f"unix:{path}", "-drive", f"if=none,id=chip,format=raw,file={chip}",
               "-device", "at24c-eeprom,drive=chip,address=0x50,rom-size=32768,bus=i2c"]
    tree = []

    def each_line(ask, count):
        if count == 0:
            tree.append(qtree_of(ask))

    _, printed, why = qemu_until(binary, scratch, devices, "done", each_line)
    sender.join(timeout=10)
    server.close()
    where = "\nThe I2C buses in QEMU's tree:\n" + (tree[0] if tree else "(no tree)")
    steps = "\nWhat the sender saw:\n" + "\n".join(str(step) for step in log)
    if why:
        return why + "; it printed:\n" + printed + where + steps
    wanted = ["holds no update", f"Complete: {sent['blocks']} blocks, {sent['again']} asked again",
              f"version 1.2 waits, {UPDATE_SIZE} bytes, check {check:08X}", f"holds version 1.2, {UPDATE_SIZE} bytes",
              "Cancelled: 0 blocks, 0 asked again", "done"]
    got = [line for line in printed.strip().split("\n") if line]
    if got != wanted:
        return "it should print:\n" + "\n".join(wanted) + "\nit printed:\n" + printed + where + steps
    held, whole = chip.read_bytes(), b"".join(blocks)
    if held[:len(whole)] != whole:
        return "the chip does not hold the image the sender sent" + where
    if held[len(whole):] != b"\xff" * (len(held) - len(whole)):
        return "the chip was written after the image"
    return None


CLOCK_CHIP = targets.REPO / "examples" / "clock_chip"


def clock_chip_check(scratch):
    """examples/clock_chip on lm3s6965evb with QEMU's DS1338, whose clock
    is the board's own (`-rtc clock=vm` under `-icount`): None, or what
    is wrong. Held: the date and the minute QEMU was started at, the set
    taken, and each read after it a second after the one before, from
    the second set; a seconds read straight after a set is never held."""
    program = targets.Program("examples/clock_chip", CLOCK_CHIP, "main.zeno")
    binary, said = built(program, scratch / "clock_chip", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    devices = ["-device", "ds1338,address=0x68,bus=i2c", "-icount", "shift=7,align=off",
               "-rtc", "base=2026-12-14T08:15:02,clock=vm"]
    tree = []

    def each_line(ask, count):
        if count == 0:
            tree.append(qtree_of(ask))

    _, printed, why = qemu_until(binary, scratch, devices, "done", each_line)
    where = "\nThe I2C buses in QEMU's tree:\n" + (tree[0] if tree else "(no tree)")
    if why:
        return why + "; it printed:\n" + printed + where
    got = [line for line in printed.strip().split("\n") if line]
    wrong = "it printed:\n" + printed + where
    if len(got) != 6 or not got[0].startswith("2026-12-14 08:15:") or not got[0].endswith(" Monday"):
        return "the first line is not the date and minute QEMU began at; " + wrong
    if got[1] != "set true" or got[5] != "done":
        return wrong
    set_at = datetime.datetime(2027, 2, 28, 23, 59, 58)
    for count, line in enumerate(got[2:5]):
        try:
            read = datetime.datetime.strptime(line, "%Y-%m-%d %H:%M:%S %A")
        except ValueError:
            return f"line {count + 3} is no date; " + wrong
        if line.split()[-1] != read.strftime("%A"):
            return f"line {count + 3} names another day; " + wrong
        if read - set_at != datetime.timedelta(seconds=count + 1):
            return f"line {count + 3} is not {count + 1} s after the second set; " + wrong
    return None


SAVED = targets.REPO / "examples" / "saved"


def saved_check(scratch):
    """examples/saved on lm3s6965evb: None, or what is wrong. Held: the
    first life finds no settings in the board's storage (QEMU's RAM
    starts as zeros, which `keep` does not take for a record), saves new
    ones and restarts; the second life loads what the first saved."""
    program = targets.Program("examples/saved", SAVED, "main.zeno")
    binary, said = built(program, scratch / "saved", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    _, printed, why = qemu_until(binary, scratch, [], "done")
    if why:
        return why + "; it printed:\n" + printed
    wanted = ["saves 0: 12000 mV, 8000 mA, soft start true, address 1", "saved true",
              "saves 1: 13250 mV, 8000 mA, soft start true, address 7", "done"]
    got = [line for line in printed.strip().split("\n") if line]
    if got != wanted:
        return "it should print:\n" + "\n".join(wanted) + "\nit printed:\n" + printed
    return None


MENU = targets.REPO / "examples" / "menu"

# What each life of examples/menu is sent once it says `ready`, and all
# it prints (decision 110): the first life changes the draft, keeps it
# with `ok` and starts the board again; the second loads what was saved.
MENU_LIVES = [b"target 13250\nstep soak 9000 30\nshow\nok\nrestart\n", b"show\ncancel\nend\n"]
MENU_SAID = [
    "ready: 12000 mV 8000 mA address 1", "target 13250 mV", "3 steps",
    "kept: 12000 mV 8000 mA address 1; burn-in: warm 5000 mV 60 s, full 12000 mV 600 s",
    "draft: 13250 mV 8000 mA address 1; burn-in: warm 5000 mV 60 s, full 12000 mV 600 s, soak 9000 mV 30 s",
    "saved true",
    "ready: 13250 mV 8000 mA address 1",
    "kept: 13250 mV 8000 mA address 1; burn-in: warm 5000 mV 60 s, full 12000 mV 600 s",
    "draft: 13250 mV 8000 mA address 1; burn-in: warm 5000 mV 60 s, full 12000 mV 600 s",
    "cancelled", "done",
]


def menu_check(scratch):
    """examples/menu on lm3s6965evb: None, or what is wrong. Each life is
    sent its lines on UART1 once it says `ready`. Held: the draft changes
    and the kept settings do not until `ok`; after the restart the board
    loads what `ok` saved, and the profile, which is not saved, is the
    first one again."""
    program = targets.Program("examples/menu", MENU, "main.zeno")
    binary, said = built(program, scratch / "menu", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    path = scratch / "menu.sock"
    if path.exists():
        path.unlink()
    server = socket.socket(socket.AF_UNIX)
    server.bind(str(path))
    server.listen(1)
    talk = []
    taker = threading.Thread(target=lambda: talk.append(server.accept()[0]), daemon=True)
    taker.start()
    said_file = open(scratch / "qemu-said.txt", "wb")
    qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-monitor", "none", "-semihosting",
                             "-kernel", str(binary), "-serial", "stdio", "-serial", f"unix:{path}"],
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=said_file)
    got, printed, rest, sent = [], "", b"", 0
    try:
        os.set_blocking(qemu.stdout.fileno(), False)
        start = time.time()
        while "done" not in got:
            ended = qemu.poll() is not None
            if time.time() - start > LONGEST_ON_BOARD:
                return f"the program did not print `done` in {LONGEST_ON_BOARD} s; it printed:\n" + printed
            more = qemu.stdout.read()
            if not more:
                if ended:
                    return f"the program did not print `done` before QEMU ended with {qemu.returncode}; it printed:\n" + printed
                time.sleep(0.01)
                continue
            rest += more
            printed += more.decode(errors="replace").replace("\r", "")
            while b"\n" in rest:
                line, rest = rest.split(b"\n", 1)
                line = line.decode(errors="replace").replace("\r", "")
                if not line:
                    continue
                got.append(line)
                if line.startswith("ready: ") and sent < len(MENU_LIVES):
                    while not talk and time.time() - start < LONGEST_ON_BOARD:
                        time.sleep(0.01)
                    talk[0].sendall(MENU_LIVES[sent])
                    sent += 1
    finally:
        qemu.kill()
        qemu.wait()
        said_file.close()
        server.close()
    if got != MENU_SAID:
        return "it should print:\n" + "\n".join(MENU_SAID) + "\nit printed:\n" + printed
    return None


SUPPLY_CONSOLE = targets.REPO / "examples" / "supply_console"

# What examples/supply_console is sent once it says `ready`, and all it
# prints but its blank lines (decision 119): the help page, the status
# and the JSON are texts over several lines, each one text in the built
# program, so the default text room holds them.
SUPPLY_CONSOLE_SENT = b"help\nset v 5\nset i 0.25\non\nstatus\njson\nset x 1\nblink\nquit\n"
SUPPLY_CONSOLE_SAID = [
    "ready",
    "Commands", "  help            this page", "  status          what the supply is doing",
    "  set v <volts>   0.00 to 30.00", "  set i <amps>    0.000 to 5.000", "  on | off        the output",
    "  json            the status for a program", "A line ends with Enter. \"quit\" leaves.",
    "ok", "ok", "ok",
    "PSU-3005", "  output         ON", "  voltage      5.00 V", "  current     0.250 A", "  limit       3.000 A",
    "  power         1.2 W",
    "{", '  "name": "PSU-3005",', '  "on": true,', '  "volts": 5.00,', '  "amps": 0.250', "}",
    "error: set v takes 0.00 to 30.00 volts, set i 0.000 to 5.000 amps",
    "error: no command `blink`. Try `help`",
    "done",
]


def supply_console_check(scratch):
    """examples/supply_console on lm3s6965evb, built with the default
    text room: None, or what is wrong. It is sent its lines on UART1 once
    it says `ready`, and what it prints is what `zeno run` prints."""
    program = targets.Program("examples/supply_console", SUPPLY_CONSOLE, "main.zeno")
    binary, said = built(program, scratch / "supply_console", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    path = scratch / "supply_console.sock"
    if path.exists():
        path.unlink()
    server = socket.socket(socket.AF_UNIX)
    server.bind(str(path))
    server.listen(1)
    talk = []
    taker = threading.Thread(target=lambda: talk.append(server.accept()[0]), daemon=True)
    taker.start()
    said_file = open(scratch / "qemu-said.txt", "wb")
    qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-monitor", "none", "-semihosting",
                             "-kernel", str(binary), "-serial", "stdio", "-serial", f"unix:{path}"],
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=said_file)
    got, printed, rest = [], "", b""
    try:
        os.set_blocking(qemu.stdout.fileno(), False)
        start = time.time()
        while "done" not in got:
            ended = qemu.poll() is not None
            if time.time() - start > LONGEST_ON_BOARD:
                return f"the program did not print `done` in {LONGEST_ON_BOARD} s; it printed:\n" + printed
            more = qemu.stdout.read()
            if not more:
                if ended:
                    return f"the program did not print `done` before QEMU ended with {qemu.returncode}; it printed:\n" + printed
                time.sleep(0.01)
                continue
            rest += more
            printed += more.decode(errors="replace").replace("\r", "")
            while b"\n" in rest:
                line, rest = rest.split(b"\n", 1)
                line = line.decode(errors="replace").replace("\r", "")
                if not line:
                    continue
                got.append(line)
                if line == "ready":
                    while not talk and time.time() - start < LONGEST_ON_BOARD:
                        time.sleep(0.01)
                    talk[0].sendall(SUPPLY_CONSOLE_SENT)
    finally:
        qemu.kill()
        qemu.wait()
        said_file.close()
        server.close()
    if got != SUPPLY_CONSOLE_SAID:
        return "it should print:\n" + "\n".join(SUPPLY_CONSOLE_SAID) + "\nit printed:\n" + printed
    return None


CHARGER = targets.REPO / "examples" / "charger"

# All examples/charger prints (decisions 111 and 112): the journal of a
# charge, a state at a time, with the time of each change worked out by
# `date`; then, after the restart, the newest four changes as the
# board's storage kept them in a `journal`.
CHARGER_SAID = [
    "2026-12-14 23:00:00 idle -> precharge", "2026-12-14 23:10:00 precharge -> bulk",
    "2026-12-14 23:20:00 bulk -> absorb", "2026-12-14 23:30:00 absorb -> float",
    "2026-12-14 23:40:00 float -> fault 2: the battery is too hot", "2026-12-14 23:45:00 fault 2 -> idle",
    "idle, duty 0",
    "kept: the newest 4 of 6 changes",
    "2026-12-14 23:20:00 bulk -> absorb", "2026-12-14 23:30:00 absorb -> float",
    "2026-12-14 23:40:00 float -> fault 2: the battery is too hot", "2026-12-14 23:45:00 fault 2 -> idle",
    "done",
]


def charger_check(scratch):
    """examples/charger on lm3s6965evb: None, or what is wrong. Held: the
    states it goes through, each chosen by a `match` that gives a value,
    and the fault's reason, are what `zeno run` prints; the first life
    finds no change kept (QEMU's RAM starts as zeros, which a journal
    does not take for a record), keeps each change and restarts; the
    second life reads the newest four back, the oldest of them first."""
    program = targets.Program("examples/charger", CHARGER, "main.zeno")
    binary, said = built(program, scratch / "charger", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    _, printed, why = qemu_until(binary, scratch, [], "done")
    if why:
        return why + "; it printed:\n" + printed
    got = [line for line in printed.strip().split("\n") if line]
    if got != CHARGER_SAID:
        return "it should print:\n" + "\n".join(CHARGER_SAID) + "\nit printed:\n" + printed
    return None


def logger_check(scratch):
    """The logger example on lm3s6965evb with a TMP105, a DS1338, an SD card
    and the display (decision 84.5): None, or what is wrong. Held: 24 lines
    of the right shape, with temperatures that were set, in order; the
    card's block 0 and blocks of lines hold those same lines; and SSI0 is in
    mode 3, the display's, once the screen is drawn after the card's last
    block. No time of day is compared, and nothing waits a fixed time."""
    program = targets.Program("examples/logger", LOGGER, "main.zeno")
    binary, said = built(program, scratch / "logger", ["--board", str(BOARDS / "lm3s6965evb")])
    if binary is None:
        return "`zeno build --board` refused it:\n" + said
    image = scratch / "logger-sd.img"
    image.write_bytes(bytes(4 * 1024 * 1024))
    devices = ["-device", "tmp105,id=thermometer,address=0x48", "-device", "ds1338,address=0x68",
               "-rtc", "base=2026-12-10T08:15:00", "-drive", f"file={image},if=sd,format=raw"]
    step = [0]

    def each_line(ask, count):
        if count % 4 == 0 and step[0] < len(TEMPERATURES):
            ask("qom-set", path="/machine/peripheral/thermometer", property="temperature", value=TEMPERATURES[step[0]])
            step[0] += 1

    def at_end(ask):
        return ask("human-monitor-command", **{"command-line": "xp /1wx 0x40008000"})

    answer, printed, why = qemu_until(binary, scratch, devices, "done", each_line, at_end)
    if answer is None:
        image.write_bytes(bytes(4 * 1024 * 1024))
        return why + "; it printed:\n" + printed + "\nThe devices, one by one:\n" + logger_probe(scratch, devices)
    lines = [line for line in printed.splitlines() if line.strip()]
    if lines[:1] != ["an empty card"] or lines[-1:] != ["done"]:
        return "it should begin with `an empty card` and end with `done`; it printed:\n" + printed
    logged = lines[1:-1]
    shapes = [LOGGED.fullmatch(line) for line in logged]
    if len(logged) != 24 or not all(shapes):
        return "24 lines of a time and a temperature were wanted; it printed:\n" + printed
    read = [round(float(shape.group(1)) * 1000) for shape in shapes]
    if read[0] != TEMPERATURES[0] or any(t not in TEMPERATURES for t in read) or read != sorted(read) or len(set(read)) < 2:
        return f"the temperatures should be those set, in order, from the first: {read}"
    card = image.read_bytes()
    if card[:4] != b"ZLOG":
        return f"block 0 of the card should begin with ZLOG: {card[:8]!r}"
    blocks = int.from_bytes(card[4:8], "big")
    held = b"".join(card[512 * n:512 * (n + 1)] for n in range(1, blocks + 1)).decode(errors="replace")
    on_card = [line for line in held.split("\n") if line]
    if on_card != logged:
        return f"the card's {blocks} blocks should hold the lines printed; they hold:\n" + "\n".join(on_card)
    words = answer.get("return", "").split()
    format_ = int(words[-1], 16) if words else -1
    if format_ < 0 or (format_ >> 6) & 3 != 3:
        return f"SSI0 should be in mode 3 once the screen is drawn; its CR0 reads {answer}"
    return None


def same_text(one, other):
    """Is this the same text, but for the last digits of its fractions?"""
    if one == other:
        return True
    if FRACTION.split(one) != FRACTION.split(other):
        return False
    close = lambda a, b: abs(float(a) - float(b)) <= 1e-14 * max(abs(float(a)), abs(float(b)))
    return all(close(a, b) for a, b in zip(FRACTION.findall(one), FRACTION.findall(other)))


def message(errors):
    """The line that says what stopped a program."""
    return next((line for line in errors.splitlines() if line.startswith("error")), "")


def try_program(kind, program, scratch, boards):
    """For each board: "pass" | "left out" | "needs a system" | "too big" | "stopped" | "pins" | the reason it failed."""
    everywhere = lambda result: {board: result for board in boards}
    if program.name in UNDEFINED:
        return everywhere("left out")
    if program.args or NEEDS_A_SYSTEM.search(program.source()):
        return everywhere("needs a system")
    folder = scratch / kind / program.name.replace("/", "_").replace("#", "_")
    if kind == "minimal":
        # What a check stops, or would stop if nothing caught the
        # error, has no defined result without the check. The build
        # that checks says which programs those are, as in tools/minimal.py.
        first = minimal.checked_run("no-collector", program, folder / "first")[0]
        if first == "left out":
            return everywhere("left out")
        if first != "ran" or program.name in THE_SYSTEM_STOPS:
            return everywhere("stopped")
    here, why = built(program, folder / "computer", ["--no-collector"] + KINDS[kind], scratch / "quick-cc")
    if here is None:
        # A build with no collector refuses a program that shares its
        # lists; `zeno build` refuses what only `zeno run` can do.
        return everywhere("left out")
    status, out, errors = targets.run([str(here)], program.folder, program.stdin, timeout=LONGEST)
    if "the memory pool is full" in out + errors:
        # Its pool on the computer is the board's whole RAM, and it ran
        # out there: tools/targets/edge-big-tables, whose 4,000 texts are
        # for the code size of other languages (158.8).
        return everywhere("too big")
    if status < -1:
        return everywhere(f"the system stopped the build for the computer (signal {-status}), after it printed\n{out[-1000:]}")
    return {board: on_one_board(kind, program, folder, board, status, out, errors) for board in boards}


def on_one_board(kind, program, folder, board, status, out, errors):
    """The same program on one board, held to what it did on the computer."""
    if OWN_PINS[board] and USES_THE_BOARD.search(program.source()):
        return "pins"
    there, why = built(program, folder / board, ["--board", str(BOARDS / board)] + KINDS[kind])
    if there is None:
        if re.search(r"region `?(RAM|FLASH)'? overflowed|will not fit in region|leave the stack less than|more than the flash of this board", why):
            return "too big"
        return "the build for the board failed:\n" + why[-3000:]
    status_there, out_there, errors_there = on_board(there, program)
    if status_there == -1 and status != -1 and READS.search(program.source()):
        # It read to the end of what was typed, and a serial port has none.
        return "needs a system"
    same_end = (status == 0) == (status_there == 0) and (status == -1) == (status_there == -1)
    out, out_there = targets.printed(program, out), targets.printed(program, out_there)
    if same_end and same_text(out, out_there) and (status in (0, -1) or message(errors) == message(errors_there)):
        return "pass"
    ended = lambda status: "never ended" if status == -1 else "succeeded" if status == 0 else "failed"
    why = f"on the computer it {ended(status)}, on the board it {ended(status_there)}"
    if same_end and same_text(out, out_there):
        why = f"on the computer it stopped with {message(errors)!r}, on the board with {message(errors_there)!r}"
    return f"{why}\n--- on the computer it printed\n{out[-2000:]}--- on the board it printed\n{out_there[-2000:]}--- and said\n{errors_there[-2000:]}"


def size_table(found, scratch, board):
    """A table of the flash and the RAM each program takes on a board."""
    print(f"On `boards/{board}`:\n")
    print("| program | flash, checked | flash, `--minimal` | RAM, checked | RAM, `--minimal` |")
    print("|---|---|---|---|---|")
    for program in found:
        row = []
        for kind in KINDS:
            folder = scratch / "sizes" / board / kind / program.name.replace("/", "_")
            there, _ = built(program, folder, ["--board", str(BOARDS / board)] + KINDS[kind])
            if there is None:
                break
            done = subprocess.run(["arm-none-eabi-size", str(there)], capture_output=True, text=True)
            text, data, bss = (int(number) for number in done.stdout.splitlines()[1].split()[:3])
            # The first values of the variables are kept in flash too.
            row.append((text + data, data + bss))
        if len(row) == 2:
            name = program.name.replace("examples/", "").replace(".zeno", "")
            print(f"| {name} | {row[0][0]:,} | {row[1][0]:,} | {row[0][1]:,} | {row[1][1]:,} |")


def main():
    words = sys.argv[1:]
    only = words[words.index("--only") + 1] if "--only" in words else None
    jobs = int(words[words.index("--jobs") + 1]) if "--jobs" in words else (os.cpu_count() or 1)
    kinds = [kind for kind in KINDS if kind in words] or list(KINDS)
    boards = [words[words.index("--board") + 1]] if "--board" in words else list(OWN_PINS)
    if any(board not in OWN_PINS for board in boards):
        print(f"tools/board.py knows the boards {' and '.join(OWN_PINS)}, and not `{boards[0]}`")
        return 1
    missing = [tool for tool in NEEDS if shutil.which(tool) is None]
    if missing:
        print(f"tools/board.py needs {' and '.join(missing)}, and there is no such command here. On Debian and Ubuntu:\n"
              "    sudo apt-get install gcc-arm-none-eabi libnewlib-arm-none-eabi qemu-system-arm")
        return 1
    if not ZENO.exists():
        subprocess.run(["cargo", "build", "--release", "-q"], cwd=targets.REPO, check=True)
    scratch = Path(tempfile.mkdtemp(prefix="zeno-board-"))
    quick_cc = scratch / "quick-cc"
    quick_cc.write_text(QUICK_CC)
    quick_cc.chmod(0o755)
    found = [p for p in targets.programs(scratch) if only is None or only in p.name]
    if "--sizes" in words:
        for board in boards:
            size_table([p for p in found if p.name.startswith("examples/") or only], scratch, board)
            print()
        shutil.rmtree(scratch, ignore_errors=True)
        return 0

    pool = ThreadPoolExecutor(max_workers=jobs)
    failed_any = False
    for kind in kinds:
        results = list(pool.map(lambda program: try_program(kind, program, scratch, boards), found))
        for board in boards:
            counts = {"pass": 0, "left out": 0, "needs a system": 0, "stopped": 0, "pins": 0}
            too_big, failures = [], []
            for program, result in zip(found, results):
                result = result[board]
                if result in counts:
                    counts[result] += 1
                elif result == "too big":
                    too_big.append(program.name)
                else:
                    failures.append((program, result))
            total = counts["pass"] + len(failures)
            stopped = f"; {counts['stopped']}: a check stops them" if kind == "minimal" else ""
            pins = f"; {counts['pins']}: they use the board's pins, which are real ones here" if OWN_PINS[board] else ""
            print(f"{board}, {kind}: {counts['pass']} of {total} programs do on the board what they do on a computer"
                  f" ({counts['left out']} left out: a build with no collector refuses them;"
                  f" {counts['needs a system']}: they need files, words on their line, or an end to what is typed{stopped}{pins};"
                  f" {len(too_big)}: too big for the board)")
            if too_big:
                print(f"  too big for 256 KB of flash and 64 KB of RAM: {', '.join(too_big)}")
            for program, why in failures:
                failed_any = True
                print(f"\n  FAILED {program.name} ({program.folder / program.file})\n    " + why.replace("\n", "\n    "))
    for board in boards:
        if only is None or only in "the clock":
            why = clock_check(scratch, board)
            if why is None:
                print(f"{board}, the clock: it never goes back, also when SysTick begins a millisecond with interrupts held off, and 100,000 readings in a row never go back, also under -icount shift=0 and 3")
            else:
                failed_any = True
                print(f"\n  FAILED the clock of {board}\n    " + why.replace("\n", "\n    "))
        if only is None or only in "the beat":
            why = beat_check(scratch, board)
            if why is None:
                print(f"{board}, the beat: 100 sleeps of 100 us take 10 to 20 ms, and every(300 us) is called 99 or 100 times in 30 ms, "
                      "no sleep is short by the program's clock"
                      + (", and a ticker counts in whole microseconds, none late" if (BOARDS / board / "board.h").exists() else ""))
            else:
                failed_any = True
                print(f"\n  FAILED the beat of {board}\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/loop"):
        why = beat_example_check(scratch, "examples/loop")
        if why is None:
            print("lm3s6965evb, the loop: examples/loop keeps its beat of 100 us, none late, and its voltages are the same every run")
        else:
            failed_any = True
            print("\n  FAILED the loop of examples/loop\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/drive"):
        why = beat_example_check(scratch, "examples/drive")
        if why is None:
            print("lm3s6965evb, the drive: examples/drive keeps its beat of 100 us, none late, and its duties are the ones Python's sums give")
        else:
            failed_any = True
            print("\n  FAILED the drive of examples/drive\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/rms"):
        why = rms_check(scratch)
        if why is None:
            print("lm3s6965evb, the meter's sums: examples/rms prints its RMS and harmonics as `zeno run` does, "
                  "a cycle in whole numbers below 1,000 us and in f32 more than twice that")
        else:
            failed_any = True
            print("\n  FAILED the meter's sums of examples/rms\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/wave"):
        why = wave_check(scratch)
        if why is None:
            print("lm3s6965evb, the wave: examples/wave prints its sums as `zeno run` does, its buffers of 512 i16 take below 2,304 bytes "
                  "of the pool, and its table of 256 i16 is 512 bytes of flash")
        else:
            failed_any = True
            print("\n  FAILED the wave of examples/wave\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/worklist"):
        why = worklist_check(scratch)
        if why is None:
            print("lm3s6965evb, the work list: examples/worklist prints what `zeno run` prints, its task working through "
                  "a list of jobs by functions that were lent it")
        else:
            failed_any = True
            print("\n  FAILED the work list of examples/worklist\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/image"):
        why = image_check(scratch)
        if why is None:
            crc_most, sha_most = image_bounds()
            print("lm3s6965evb, the image's sums: examples/image prints its sums as `zeno run` does, finds a bit turned over "
                  f"and a piece missing, the CRC-32 of 4,096 bytes below {crc_most:,} us and their SHA-256 below {sha_most:,} us")
        else:
            failed_any = True
            print("\n  FAILED the image's sums of examples/image\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "walked"):
        why = walked_check(scratch)
        if why is None:
            print("lm3s6965evb, a loop that walks its list where it lies: 12,000 bytes in a pool of 32,768, "
                  "the CRC-32 zlib's and the pool as it was")
        else:
            failed_any = True
            print("\n  FAILED the loop that walks its list where it lies\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/slip"):
        why = slip_check(scratch)
        if why is None:
            print("lm3s6965evb, SLIP: examples/slip takes a frame of 7,000 bytes to the line and back in the pool of 32,768, "
                  "each loop walking its list where it lies, and prints what `zeno run` prints")
        else:
            failed_any = True
            print("\n  FAILED SLIP of examples/slip\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/base64"):
        why = base64_check(scratch)
        if why is None:
            print("lm3s6965evb, Base64: examples/base64 takes a log of 3,000 bytes to text and back in the pool of 32,768, "
                  "each walk of a list walking it where it lies, and prints what `zeno run` prints")
        else:
            failed_any = True
            print("\n  FAILED Base64 of examples/base64\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/hexfile"):
        why = hexfile_check(scratch)
        if why is None:
            print("lm3s6965evb, Intel HEX: examples/hexfile reads a file line by line into the image of a flash, "
                  "and prints what `zeno run` prints")
        else:
            failed_any = True
            print("\n  FAILED Intel HEX of examples/hexfile\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/display"):
        why = screen_check(scratch)
        if why is None:
            print("lm3s6965evb, the screen: examples/display draws what examples/display/screen.expected holds")
        else:
            failed_any = True
            print("\n  FAILED the screen of examples/display\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/panel"):
        why = panel_check(scratch)
        if why is None:
            print("lm3s6965evb, the panel: examples/panel takes seven presses of QEMU's buttons and two at once, and its screen is screen.expected")
        else:
            failed_any = True
            print("\n  FAILED the panel of examples/panel\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/knob"):
        why = knob_check(scratch)
        if why is None:
            print("lm3s6965evb, the knob: examples/knob takes three clicks right and two left on QEMU's keys up and down, a step a change, and its screen is screen.expected")
        else:
            failed_any = True
            print("\n  FAILED the knob of examples/knob\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/net"):
        why = net_check(scratch)
        if why is None:
            print("lm3s6965evb, the network: examples/net answers ARP, pings of 0 to 1472 bytes and 200 UDP echoes, and says how many by broadcast, on QEMU's socket network")
        else:
            failed_any = True
            print("\n  FAILED the network of examples/net\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/modbus_tcp") and not user_network():
        print("lm3s6965evb, Modbus over TCP: left out, because this QEMU has no user network (`-nic user`)")
    elif "lm3s6965evb" in boards and (only is None or only in "examples/modbus_tcp"):
        why = tcp_check(scratch)
        if why is None:
            print(f"lm3s6965evb, Modbus over TCP: examples/modbus_tcp answers this computer's TCP through QEMU's user network: "
                  f"writes, reads, refusals, two requests in one send, one in two parts, two callers {TCP_ROUNDS} times, {TCP_MANY} requests in one send from each and "
                  f"{TCP_CALLERS} callers in a row")
        else:
            failed_any = True
            print("\n  FAILED Modbus over TCP of examples/modbus_tcp\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/dhcp") and not user_network():
        print("lm3s6965evb, an address by DHCP: left out, because this QEMU has no user network (`-nic user`)")
    elif "lm3s6965evb" in boards and (only is None or only in "examples/dhcp"):
        why = dhcp_check(scratch)
        if why is None:
            print(f"lm3s6965evb, an address by DHCP: examples/dhcp asks QEMU's user network, says \"{DHCP_SAYS}\", "
                  f"and answers {DHCP_ECHOES} UDP echoes at that address")
        else:
            failed_any = True
            print("\n  FAILED the address by DHCP of examples/dhcp\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/http_get") and not user_network():
        print("lm3s6965evb, a call out over HTTP: left out, because this QEMU has no user network (`-nic user`)")
    elif "lm3s6965evb" in boards and (only is None or only in "examples/http_get"):
        why = http_check(scratch)
        if why is None:
            print(f"lm3s6965evb, a call out over HTTP: examples/http_get calls this computer through QEMU's user network "
                  f"{HTTP_CALLS} times, and prints each answer, every fifth a long one, and gives up the one call never answered")
        elif why is False:
            print(f"lm3s6965evb, a call out over HTTP: left out, because port {http_port()} of this computer is taken")
        else:
            failed_any = True
            print("\n  FAILED the call out over HTTP of examples/http_get\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/page") and not user_network():
        print("lm3s6965evb, the page: left out, because this QEMU has no user network (`-nic user`)")
    elif "lm3s6965evb" in boards and (only is None or only in "examples/page"):
        why = page_check(scratch)
        if why is None:
            print(f"lm3s6965evb, the page: examples/page answers this computer's HTTP through QEMU's user network: "
                  f"the page, its bytes page.html's, its status as JSON, a change wanted and kept, a 400 that says why, a 422, a 404, a head in two segments, "
                  f"a request longer than it takes refused, two callers that say nothing reset, "
                  f"{PAGE_CALLS} calls one after another, each closed by the board, "
                  f"and {PAGE_MIXED} callers that make TCP hard, two at a time"
                  + (f", after which {PAGE_POOL[0]} bytes of its pool of 32768 were cut (at most {PAGE_POOL_MOST}), "
                     f"and /status said the same of its pool" if PAGE_POOL and PAGE_POOL[0] else "")
                  + (f"; with a page of {PAGE_BIG} bytes in the same pool, {PAGE_POOL[1]} were cut" if len(PAGE_POOL) > 1 else ""))
        else:
            failed_any = True
            print("\n  FAILED the page of examples/page\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/mqtt"):
        why = mqtt_check(scratch)
        if why is None:
            print("lm3s6965evb, the broker: examples/mqtt, behind a router this program is, with the name server and the broker on other networks: "
                  "an address and a name server by DHCP, the name asked and answered through the router (after answers that are none), MQTT 3.1.1, "
                  "readings in order through acknowledgements late and in parts and windows small and shut, setpoints in pieces and as fast as the window lets, "
                  "a packet longer than its room passed over, a close, a close in the middle of a packet, a silent broker, a silent name server, "
                  "a lease renewed and a lease lost, as fast as QEMU goes and at the chip's speed"
                  + (f"; {max(MQTT_POOL)} bytes of its pool cut at most (no more than {MQTT_POOL_MOST})" if MQTT_POOL else ""))
        else:
            failed_any = True
            print("\n  FAILED the broker of examples/mqtt\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/scpi") and not user_network():
        print("lm3s6965evb, the supply: left out, because this QEMU has no user network (`-nic user`)")
    elif "lm3s6965evb" in boards and (only is None or only in "examples/scpi"):
        why = supply_check(scratch)
        if why is None:
            print("lm3s6965evb, the supply: examples/scpi told in SCPI by TCP on port 5025 and on its serial port: "
                  "identity, levels set and asked in long and short forms, MIN and MAX, measurements, the errors in order, "
                  "the event bits, a line in three parts, bytes that are no text, lines too long on both, "
                  f"twenty more callers, lines made to be hard, and {SUPPLY_ROUNDS} lines of five commands answered as Python's '%+.5E', "
                  "the pool as it was after them, as fast as QEMU goes and at the chip's speed"
                  + (f"; {max(SUPPLY_POOL)} bytes of its pool cut at most (no more than {SUPPLY_POOL_MOST})" if SUPPLY_POOL else ""))
        else:
            failed_any = True
            print("\n  FAILED the supply of examples/scpi\n    " + why.replace("\n", "\n    "))
    version = qemu_version()
    if "lm3s6965evb" in boards and (only is None or only in "examples/fat") and version in LOGGER_LEFT_OUT:
        print(f"lm3s6965evb, the volume: left out on QEMU {version}: {LOGGER_LEFT_OUT[version]}")
    elif "lm3s6965evb" in boards and (only is None or only in "examples/fat"):
        why = fat_check(scratch)
        if why is None:
            print("lm3s6965evb, the volume: examples/fat lists the card's folder, reads a file, and adds 40 lines to LOG.CSV")
        else:
            failed_any = True
            print("\n  FAILED the volume of examples/fat\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/meter"):
        why = meter_check(scratch)
        if why is None:
            print("lm3s6965evb, the master: examples/meter asks the meter on UART1, and prints what the meter's script makes it")
        else:
            failed_any = True
            print("\n  FAILED the master of examples/meter\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/modem"):
        why = modem_check(scratch)
        if why is None:
            print("lm3s6965evb, the modem: examples/modem asks the modem on UART1, sends a message ended by Ctrl-Z, "
                  "and lines up its report as `zeno run` does")
        else:
            failed_any = True
            print("\n  FAILED the modem of examples/modem\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "the second life"):
        why = restart_check(scratch)
        if why is None:
            print("lm3s6965evb, the second life: restart() starts the board again, and the storage outlasts it, twice")
        else:
            failed_any = True
            print("\n  FAILED the second life\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "the stack"):
        why = stack_check(scratch)
        if why is None:
            print(f"lm3s6965evb, the stack: built with --stack {STACK_ROOM}, a deep first life, restart(), and the second life reads its own depth; "
                  "a recursion that reads nothing goes past the stack's room and stops with one line; "
                  f"a recursion of large frames {STACK_FITS[0]} deep fits, and each of the twelve past it stops with the line; "
                  "a recursion that reads a float 24 to 44 deep in 3072 bytes ends or stops with the line; never an access where there is no memory; "
                  f"without --stack, at the largest --pool that builds ({LARGEST_POOL[0][0]}), the board starts and reads its stack "
                  f"{LARGEST_POOL[0][1]} deep of {LARGEST_POOL[0][2]}")
        else:
            failed_any = True
            print("\n  FAILED the stack\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/update") and version in UPDATE_LEFT_OUT:
        print(f"lm3s6965evb, the update: left out on QEMU {version}: {UPDATE_LEFT_OUT[version]}")
    elif "lm3s6965evb" in boards and (only is None or only in "examples/update"):
        why = update_check(scratch)
        if why is None:
            print("lm3s6965evb, the update: examples/update receives an image over UART1, keeps it in the 24C256, starts again, and its second life reads the note")
        else:
            failed_any = True
            print("\n  FAILED the update of examples/update\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/guard"):
        why = guard_check(scratch)
        if why is None:
            print("lm3s6965evb, the guard: examples/guard lives four times on UART1's commands, two lives begun by the watchdog after 400 ms with no feed")
        else:
            failed_any = True
            print("\n  FAILED the guard of examples/guard\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/clock_chip") and version in CLOCK_LEFT_OUT:
        print(f"lm3s6965evb, the clock chip: left out on QEMU {version}: {CLOCK_LEFT_OUT[version]}")
    elif "lm3s6965evb" in boards and (only is None or only in "examples/clock_chip"):
        why = clock_chip_check(scratch)
        if why is None:
            print("lm3s6965evb, the clock chip: examples/clock_chip reads QEMU's DS1338, sets it, and reads it a second apart as the month turns")
        else:
            failed_any = True
            print("\n  FAILED the clock chip of examples/clock_chip\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/saved"):
        why = saved_check(scratch)
        if why is None:
            print("lm3s6965evb, the settings: examples/saved finds none, saves its settings with `keep`, starts again, and its second life loads them")
        else:
            failed_any = True
            print("\n  FAILED the settings of examples/saved\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/menu"):
        why = menu_check(scratch)
        if why is None:
            print("lm3s6965evb, the menu: examples/menu changes a copy of its settings on UART1's lines, keeps it on `ok`, "
                  "starts again and loads what was saved")
        else:
            failed_any = True
            print("\n  FAILED the menu of examples/menu\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/supply_console"):
        why = supply_console_check(scratch)
        if why is None:
            print("lm3s6965evb, the console: examples/supply_console answers UART1's lines with its help page, status and JSON, "
                  "texts over several lines, in the default text room")
        else:
            failed_any = True
            print("\n  FAILED the console of examples/supply_console\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/charger"):
        why = charger_check(scratch)
        if why is None:
            print("lm3s6965evb, the charger: examples/charger goes through its states, each chosen by a `match` that gives a value, "
                  "keeps each change in a journal, starts again and reads the newest four back")
        else:
            failed_any = True
            print("\n  FAILED the charger of examples/charger\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "the flood"):
        why = flood_check(scratch)
        if why is None:
            print("lm3s6965evb, the flood: 5000 bytes sent at once to UART1 come whole and in order, past a full ring")
        else:
            failed_any = True
            print("\n  FAILED the flood\n    " + why.replace("\n", "\n    "))
    if "lm3s6965evb" in boards and (only is None or only in "examples/logger") and version in LOGGER_LEFT_OUT:
        print(f"lm3s6965evb, the logger: left out on QEMU {version}: {LOGGER_LEFT_OUT[version]}")
    elif "lm3s6965evb" in boards and (only is None or only in "examples/logger"):
        why = logger_check(scratch)
        if why is None:
            print("lm3s6965evb, the logger: examples/logger logs 24 readings to the card, and draws in mode 3 after it")
        else:
            failed_any = True
            print("\n  FAILED the logger of examples/logger\n    " + why.replace("\n", "\n    "))
    shutil.rmtree(scratch, ignore_errors=True)
    return 1 if failed_any else 0


if __name__ == "__main__":
    sys.exit(main())
