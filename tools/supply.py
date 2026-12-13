"""The bench supply of examples/scpi on QEMU's lm3s6965evb, for tools/board.py.

A real TCP of this computer calls port 5025 of the board through QEMU's
user network (`-nic user,hostfwd`), and the board's UART1 is a socket
of this file. The supply is told what to do in SCPI on both, as a bench
program or a person at a terminal would: identity, levels set and asked,
long and short forms, MIN and MAX, measurements, the error queue in
order, -108 for what a question does not take, the event bits, a line
that comes in three parts, bytes that are no text, a line too long on
the serial port (one -363, and nothing of its tail read), a second
caller, a line too long with no end (its caller is reset), twenty more
callers, `nan` and `inf` refused as levels, and lines made to be hard
(199 colons, 199 semicolons, a header of 199 letters, 190 digits, 33
questions on a line). Then many lines of five commands, each answer
held to Python's own `'%+.5E'`.

The board says how much of its memory pool it has cut with the
example's own `DIAG:POOL?`: with no collector that is the most it ever
needed at once.

    run(elf, devices, rounds) -> (problems, pool_cut, printed)
"""

import os
import socket
import subprocess
import tempfile
import threading
import time

# The hard lines: (what is sent, the answer wanted, or None where only
# going on is wanted). Each is 200 bytes or less with its end, as the
# board takes them (docs/scpi.md).
HARD = [
    ("VOLT?;" * 33, ";".join(["+5.00000E+00"] * 33)),
    (("MEAS:CURR?;" * 18)[:199], None),
    (("SOURCE:VOLTAGE:LEVEL?;" * 9)[:199], ";".join(["+5.00000E+00"] * 9)),
    (("SYST:ERR?;" * 20)[:199], None),
    ("A" * 199, None),
    (":" * 199, None),
    (";" * 199, None),
    (("a:" * 100)[:199], None),
    ("VOLT " + " " * 180 + "5", None),
    ("VOLT " + "1" * 190, None),
    ("VOLT 1e-300;VOLT?", "+1.00000E-300"),
    (("FOO:BAR;" * 25)[:199], None),
    ("VOLT nan;VOLT?", "+1.00000E-300"),
    ("VOLT inf;VOLT -inf;VOLT 1e999;VOLT?", "+1.00000E-300"),
    ("*CLS;VOLT 5;VOLT?;SYST:ERR?", '+5.00000E+00;0,"No error"'),
]


def free_port():
    probe = socket.socket()
    probe.bind(("127.0.0.1", 0))
    port = probe.getsockname()[1]
    probe.close()
    return port


def line_of(link):
    """One line from `link`, with its end; what came before an end or a
    reset otherwise."""
    got = b""
    while not got.endswith(b"\n"):
        try:
            more = link.recv(400)
        except (socket.timeout, ConnectionResetError):
            break
        if not more:
            break
        got += more
    return got.decode(errors="replace")


def run(elf, devices=(), rounds=500):
    """Run examples/scpi built in `elf`: (the problems seen, how many bytes
    of the pool were cut at most, what the board printed)."""
    port = free_port()
    folder = tempfile.mkdtemp()
    path = os.path.join(folder, "uart1")
    listener = socket.socket(socket.AF_UNIX)
    listener.bind(path)
    listener.listen(1)
    listener.settimeout(20)
    qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-monitor", "none", "-semihosting",
                             "-kernel", str(elf), "-serial", "stdio", "-serial", "unix:" + path,
                             "-nic", f"user,hostfwd=tcp:127.0.0.1:{port}-10.0.2.15:5025", *devices],
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    lines = []
    threading.Thread(target=lambda: [lines.append(line.decode(errors="replace").rstrip()) for line in qemu.stdout], daemon=True).start()
    printed = lambda: "\n".join(line for line in lines if not line.startswith(("Timer", "Warning")))
    problems = []
    pools = []
    links = []

    def check(name, good, shown=""):
        if not good:
            problems.append(f"{name}: {shown!r}")

    def call():
        link = socket.create_connection(("127.0.0.1", port), timeout=20)
        link.settimeout(20)
        link.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        links.append(link)
        return link

    def ask(link, text):
        link.sendall(text.encode() + b"\n")
        return line_of(link)

    def pool(link):
        said = ask(link, "DIAG:POOL?")
        try:
            cut = int(said.split(",")[0])
        except ValueError:
            problems.append(f"DIAG:POOL? said {said!r}")
            return None
        pools.append(cut)
        return cut

    try:
        try:
            uart, _ = listener.accept()
        except OSError:
            return ["QEMU did not open UART1"], None, printed()
        uart.settimeout(20)
        end = time.time() + 30
        while "ready" not in lines and time.time() < end and qemu.poll() is None:
            time.sleep(0.01)
        if "ready" not in lines:
            return ["the board never said `ready`"], None, printed()
        time.sleep(0.3)
        a = call()
        got = ask(a, "*IDN?")
        check("who it is", got == "ZENO,BENCH-A,0,0.42\n", got)
        got = ask(a, "VOLT 12.5;CURR 500 mA;OUTP ON;VOLT?;CURR?;OUTP?")
        check("set and asked on one line", got == "+1.25000E+01;+5.00000E-01;1\n", got)
        got = ask(a, "meas:volt?;:measure:current:dc?")
        check("measured", got == "+1.24980E+01;+5.00000E-01\n", got)
        got = ask(a, "SOURCE:VOLTAGE:LEVEL 1.25E1 V;VOLT? MAX;VOLT? MIN")
        check("long forms, the most and the least", got == "+3.00000E+01;+0.00000E+00\n", got)
        a.sendall(b"VOLT 99\nVOLT\nFOO:BAR 1\nVOLT abc\nVOLT? 7\nOUTP? 1\n")
        got = ask(a, "SYST:ERR?;SYST:ERR?;SYST:ERR?;SYST:ERR?;SYST:ERR?;SYST:ERR?;SYST:ERR?")
        check("six errors kept in order", got == '-222,"Data out of range";-109,"Missing parameter";-113,"Undefined header";'
              '-104,"Data type error";-108,"Parameter not allowed";-108,"Parameter not allowed";0,"No error"\n', got)
        got = ask(a, "*ESR?;*ESR?")
        check("the event bits, once", got == "48;0\n", got)
        a.sendall(b"VOLT 5;")
        time.sleep(0.3)
        a.sendall(b"VOL")
        time.sleep(0.3)
        got = ask(a, "T?")
        check("a line in three parts", got == "+5.00000E+00\n", got)
        a.sendall(b"\xff\xfe*IDN?\n")
        got = ask(a, "SYST:ERR?")
        check("bytes that are no text", got == '-101,"Invalid character"\n', got)
        uart.sendall(b"VOLT 3.3;VOLT?\n")
        got = line_of(uart)
        check("by the serial port", got == "+3.30000E+00\n", got)
        # 290 bytes with no end: the first 200 are taken, the rest passed
        # over. Were the tail read, VOLT would be 9 and VOLT? answered.
        uart.sendall(b"VOLT 9;" * 40 + b"VOLT?\nSYST:ERR?;SYST:ERR?\n")
        got = line_of(uart)
        check("a line too long on the serial port: one -363, nothing of its tail", got == '-363,"Input buffer overrun";0,"No error"\n', got)
        got = ask(a, "VOLT?")
        check("and the caller sees what the serial port set", got == "+3.30000E+00\n", got)
        # The first line of a new length cuts its blocks from the pool
        # once (with no collector blocks are kept, never joined): the
        # pool is read after one such line, and must then stay put.
        ask(a, "VOLT 0.0;CURR 1 mA;VOLT?;CURR?;MEAS:VOLT?")
        first = pool(a)
        good = 0
        for n in range(rounds):
            volts = (n % 300) / 10
            amps = (n % 3000 + 1) / 1000
            wanted = "%+.5E;%+.5E;%+.5E\n" % (volts, amps, volts - 0.002)
            if ask(a, "VOLT %.1f;CURR %d mA;VOLT?;CURR?;MEAS:VOLT?" % (volts, n % 3000 + 1)) == wanted:
                good += 1
        check(f"{rounds} lines of five commands", good == rounds, f"{good} right")
        after = pool(a)
        if first is not None and after is not None:
            check("the pool as it was after the lines", first == after, f"{first}, then {after}")
        b = call()
        got = ask(b, "OUTP OFF;OUTP?")
        check("a second caller", got == "0\n", got)
        b.sendall(b"X" * 300)
        time.sleep(1.0)
        try:
            gone = b.recv(10) == b""
        except ConnectionResetError:
            gone = True
        except socket.timeout:
            gone = False
        check("a line too long with no end resets its caller", gone)
        for n in range(20):
            c = call()
            got = ask(c, "VOLT %d;VOLT?" % n)
            check("one of twenty more callers", got == "%+.5E\n" % n, got)
            c.sendall(b"Y" * (150 + 7 * n))
            time.sleep(0.05)
            c.close()
            time.sleep(0.1)
        pool(a)
        ask(a, "VOLT 5")
        for text, wanted in HARD:
            # A line that asks is answered on one line; one that asks
            # nothing is answered with nothing.
            if "?" in text:
                got = ask(a, text)
            else:
                a.sendall(text.encode() + b"\n")
                got = None
            if wanted is not None:
                check(f"the hard line {text[:24]!r}", got == wanted + "\n", got)
            pool(a)
        got = ask(a, "*IDN?")
        check("and it goes on", got == "ZENO,BENCH-A,0,0.42\n", got)
    except OSError as error:
        problems.append(f"stopped: {error!r}")
    finally:
        for link in links:
            link.close()
        listener.close()
        qemu.kill()
        qemu.wait()
        time.sleep(0.2)
    if qemu.returncode not in (None, -9) and not problems:
        problems.append(f"QEMU ended with {qemu.returncode}")
    return problems, (max(pools) if pools else None), printed()
