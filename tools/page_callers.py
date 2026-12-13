"""Callers of examples/page that make TCP hard, for tools/board.py.

The board runs on QEMU's lm3s6965evb behind QEMU's socket network
(`-nic socket`), so every frame it sends comes here, and every frame it
gets is made here: a TCP of this file's own, two callers at a time.
Each caller, chosen by a random generator with a fixed seed, says its
own largest segment in its opening (none, 536, 1460, a small one, an
odd option, one too small, one too big, options among no-ops), has a
big window, a small one or one it shuts now and then, loses no
segments or some, acknowledges each segment, every second one or half
of one, may send its request in two parts or with its own close, and
may lose its opening. Each must get the head and the page's bytes (or
the status), in segments no longer than it said, never past its
window, ended with the board's close. A caller not done in its time
(a minute unless told) is said, and holds its place until the board
gives it up too (its reset): no new caller is started in that place
before then.

At the end the board's memory is read through QEMU's monitor: how much
of the memory pool the board has cut, which with no collector is the
most it ever needed at once. Then `/status` is asked twice by a plain
caller, and the second answer's own reading of the pool (`import memory`)
must be the monitor's number, and its stack within the stack's room.

    run(elf, page_bytes, calls, seed, devices) -> (problems, pool_cut, printed)
"""

import json
import os
import random
import socket
import struct
import subprocess
import tempfile
import threading
import time

FIN, SYN, RST, PSH, ACK = 1, 2, 4, 8, 16
ME = bytes.fromhex("52540012aa01")
BOARD = bytes.fromhex("020000000001")
MY_IP = bytes([10, 0, 2, 2])
BOARD_IP = bytes([10, 0, 2, 15])


def checksum(data):
    if len(data) % 2:
        data += b"\0"
    total = sum(struct.unpack("!%dH" % (len(data) // 2), data))
    while total > 0xFFFF:
        total = (total & 0xFFFF) + (total >> 16)
    return total ^ 0xFFFF


def segment(port, sequence, acknowledged, flags, window, options=b"", data=b""):
    """A frame from this computer's port `port` to the board's port 80."""
    words = 5 + len(options) // 4
    tcp = struct.pack("!HHIIBBHHH", port, 80, sequence & 0xFFFFFFFF, acknowledged & 0xFFFFFFFF, words << 4, flags, window, 0, 0)
    tcp += options + data
    total = checksum(MY_IP + BOARD_IP + struct.pack("!BBH", 0, 6, len(tcp)) + tcp)
    tcp = tcp[:16] + struct.pack("!H", total) + tcp[18:]
    ip = struct.pack("!BBHHHBBH4s4s", 0x45, 0, 20 + len(tcp), 0x1234, 0x4000, 64, 6, 0, MY_IP, BOARD_IP)
    ip = ip[:10] + struct.pack("!H", checksum(ip)) + ip[12:]
    return BOARD + ME + b"\x08\x00" + ip + tcp


def run(elf, page, calls, seed, devices=(), patience=60):
    """Run `calls` callers against the board built in `elf`: (the problems
    seen, how many bytes of the pool were cut, what the board printed).
    A caller not done in `patience` seconds is given up."""
    chance = random.Random(seed)
    folder = tempfile.mkdtemp()
    monitor = os.path.join(folder, "qmp")
    server = socket.socket()
    server.bind(("127.0.0.1", 0))
    server.listen(1)
    qemu = subprocess.Popen(["qemu-system-arm", "-M", "lm3s6965evb", "-display", "none", "-semihosting", "-kernel", str(elf),
                             "-serial", "stdio", "-nic", f"socket,connect=127.0.0.1:{server.getsockname()[1]}",
                             "-qmp", f"unix:{monitor},server,nowait", *devices],
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    server.settimeout(20)
    try:
        link, _ = server.accept()
    except OSError:
        qemu.kill()
        return ["QEMU did not join the network"], None, ""
    lines = []
    threading.Thread(target=lambda: [lines.append(line.decode(errors="replace").rstrip()) for line in qemu.stdout], daemon=True).start()
    printed = lambda: "\n".join(line for line in lines if not line.startswith(("Timer", "Warning")))
    frames = []
    lock = threading.Lock()

    def hear():
        waiting = b""
        while True:
            try:
                data = link.recv(65536)
            except OSError:
                return
            if not data:
                return
            waiting += data
            while len(waiting) >= 4 and len(waiting) >= 4 + struct.unpack("!I", waiting[:4])[0]:
                size = struct.unpack("!I", waiting[:4])[0]
                with lock:
                    frames.append(waiting[4:4 + size])
                waiting = waiting[4 + size:]

    threading.Thread(target=hear, daemon=True).start()
    problems = []
    stopped = []

    def problem(text):
        if text not in problems:
            problems.append(text)

    def send(frame):
        frame += b"\0" * max(0, 60 - len(frame))
        try:
            link.sendall(struct.pack("!I", len(frame)) + frame)
        except OSError:
            stopped.append(True)

    timers = []

    def later(delay, what):
        timers.append((time.time() + delay, what))

    class Caller:
        def __init__(self, n, plain=False):
            self.port = 20000 + n
            self.path = "/status" if plain else chance.choice(["/", "/", "/", "/status"])
            kind = "1460" if plain else chance.choice(["none", "536", "1460", "small", "odd", "tiny", "big", "nops"])
            if kind == "none":
                self.options, self.most = b"", 536
            elif kind == "536":
                self.options, self.most = bytes([2, 4, 2, 24]), 536
            elif kind == "1460":
                self.options, self.most = bytes([2, 4, 5, 180]), 1460
            elif kind == "small":
                most = chance.randint(64, 400)
                self.options, self.most = bytes([2, 4, most >> 8, most & 255]), most
            elif kind == "odd":
                self.options, self.most = bytes([2, 3, 5, 1]), 536
            elif kind == "tiny":
                self.options, self.most = bytes([2, 4, 0, 40]), 536
            elif kind == "big":
                self.options, self.most = bytes([2, 4, 35, 40]), 1460
            else:
                self.options, self.most = bytes([1, 1, 1, 3, 3, 7, 2, 4, 3, 232, 1, 0]), 1000
            if plain:
                self.window_kind, self.window, self.drop, self.acks = "big", 64000, 0, "each"
                self.split = self.closes_first = self.lose_opening = False
            else:
                self.window_kind = chance.choice(["big", "big", "small", "shut"])
                self.window = 64000 if self.window_kind == "big" else chance.randint(64, 1500)
                self.drop = chance.choice([0, 0, 0.1, 0.3])
                self.acks = chance.choice(["each", "two", "half"])
                self.split = chance.random() < 0.3
                self.closes_first = chance.random() < 0.15
                self.lose_opening = chance.random() < 0.15
            self.first = chance.randint(0, 0xFFFFFFFF)
            self.next = (self.first + 1) & 0xFFFFFFFF
            self.wanted = None
            self.got = bytearray()
            self.fin_seen = self.fin_sent = self.done = self.reset = self.shut = self.let_go = False
            self.edge = None
            self.unacknowledged = 0
            self.began = time.time()
            self.request = ("GET %s HTTP/1.1\r\nHost: board\r\n\r\n" % self.path).encode()
            self.what = "a caller of %s (largest %s, window %s %d, losing %d%%, acknowledging %s%s%s%s)" % (
                self.path, kind, self.window_kind, self.window, self.drop * 100, self.acks,
                ", in two parts" if self.split else "", ", closing first" if self.closes_first else "",
                ", its opening lost" if self.lose_opening else "")
            send(segment(self.port, self.first, 0, SYN, self.window, self.options))

        def ack(self, window=None, flags=ACK, data=b""):
            window = self.window if window is None else window
            if self.wanted is not None:
                edge = (self.wanted + window) & 0xFFFFFFFF
                if self.edge is None or ((edge - self.edge) & 0xFFFFFFFF) < 0x80000000:
                    self.edge = edge
            send(segment(self.port, self.next, self.wanted, flags, window, b"", data))
            self.next = (self.next + len(data) + (1 if flags & FIN else 0)) & 0xFFFFFFFF
            self.unacknowledged = 0

        def heard(self, frame):
            if self.done:
                if frame[34 + 13] & RST:
                    self.let_go = True
                return
            tcp = frame[34:]
            sequence, acknowledged = struct.unpack("!II", tcp[4:12])
            flags, words = tcp[13], tcp[12] >> 4
            total = struct.unpack("!H", frame[16:18])[0]
            data = frame[34 + 4 * words:14 + total]
            if flags & RST:
                if not self.fin_seen:
                    self.reset = self.done = True
                return
            if flags & SYN:
                if acknowledged != (self.first + 1) & 0xFFFFFFFF:
                    problem(f"{self.what}: its opening is acknowledged with {acknowledged}, not {self.first + 1}")
                if self.lose_opening:
                    # The opening again, saying another largest: the first counts.
                    self.lose_opening = False
                    later(0.3, lambda: send(segment(self.port, self.first, 0, SYN, self.window, bytes([2, 4, 5, 180]))))
                    return
                if self.wanted is not None:
                    return
                self.wanted = (sequence + 1) & 0xFFFFFFFF
                if self.closes_first:
                    self.ack(flags=ACK | PSH | FIN, data=self.request)
                    self.fin_sent = True
                elif self.split:
                    self.ack(flags=ACK | PSH, data=self.request[:9])
                    later(0.25, lambda: self.ack(flags=ACK | PSH, data=self.request[9:]))
                else:
                    self.ack(flags=ACK | PSH, data=self.request)
                return
            if self.wanted is None or (not data and not flags & FIN):
                return
            if len(data) > self.most:
                problem(f"{self.what}: a segment of {len(data)} bytes, longer than its largest")
            past = (sequence + len(data) - self.edge) & 0xFFFFFFFF
            if data and past and past < 0x80000000 and not (sequence == self.wanted and self.shut):
                problem(f"{self.what}: {past} bytes past its window")
            if chance.random() < self.drop:
                return
            behind = (self.wanted - sequence) & 0xFFFFFFFF
            if behind >= 0x80000000:
                self.ack(window=0 if self.shut else None)       # ahead: one before it was lost
                return
            if self.shut and data:
                return                                          # no room: the probe is not taken
            new = data[behind:]
            ends = bool(flags & FIN) and behind <= len(data)
            if not new and not (ends and not self.fin_seen):
                self.ack()
                return
            self.got += new
            self.wanted = (self.wanted + len(new)) & 0xFFFFFFFF
            if ends and not self.fin_seen:
                self.fin_seen = True
                self.wanted = (self.wanted + 1) & 0xFFFFFFFF
                if self.fin_sent:
                    self.ack()
                else:
                    self.ack(flags=ACK | FIN)
                    self.fin_sent = True
                later(0.4, self.finish)
                return
            if self.window_kind == "shut" and chance.random() < 0.5:
                self.shut = True
                self.ack(window=0)

                def open_again():
                    self.shut = False
                    if not self.fin_seen:
                        self.ack()

                later(chance.choice([0.05, 0.3, 1.4]), open_again)
                return
            if self.acks == "each":
                self.ack()
            elif self.acks == "half" and len(new) > 1:
                whole = self.wanted
                self.wanted = (whole - len(new) // 2) & 0xFFFFFFFF
                self.ack()
                self.wanted = whole
                later(0.03, lambda: None if self.fin_seen else self.ack())
            else:
                self.unacknowledged += 1
                if self.unacknowledged >= 2:
                    self.ack()
                else:
                    later(0.04, lambda: self.unacknowledged and not self.fin_seen and self.ack())

        def finish(self):
            self.done = True

        def holds(self):
            return hasattr(self, "late") and not self.let_go and time.time() - self.began < patience + 30

        def verdict(self):
            if self.reset:
                return "reset"
            if not self.fin_seen:
                return f"no close after {len(self.got)} bytes"
            at = bytes(self.got).find(b"\r\n\r\n")
            head, body = bytes(self.got[:at + 4]), bytes(self.got[at + 4:])
            if not head.startswith(b"HTTP/1.1 200 OK\r\n"):
                return f"the head is {head[:40]!r}"
            if self.path == "/" and body != page:
                return f"the page is {len(body)} bytes, not page.html's {len(page)}"
            if self.path == "/status" and not body.startswith(b'{"name"'):
                return f"the status is {body[:30]!r}"
            return None

    callers = {}
    taken = 0

    def pump():
        nonlocal taken
        now = time.time()
        for due in sorted(timers, key=lambda due: due[0]):
            if due[0] <= now:
                timers.remove(due)
                due[1]()
        with lock:
            new = frames[taken:]
            taken = len(frames)
        for frame in new:
            if frame[12:14] != b"\x08\x00" or frame[23] != 6:
                continue
            total = struct.unpack("!H", frame[16:18])[0]
            tcp = frame[34:14 + total]
            if checksum(frame[14:34]) != 0 or checksum(BOARD_IP + MY_IP + struct.pack("!BBH", 0, 6, len(tcp)) + tcp) != 0:
                problem("a frame from the board with a wrong sum")
            port = struct.unpack("!H", frame[36:38])[0]
            if port in callers:
                callers[port].heard(frame)

    cut = None
    try:
        end = time.time() + 20
        while "ready" not in lines and time.time() < end:
            time.sleep(0.01)
        if "ready" not in lines:
            return ["it did not print `ready`"], None, printed()
        time.sleep(0.2)
        started = finished = 0
        while finished < calls and not stopped:
            # A caller given up at its minute still holds its place on the
            # board until the board gives it up too (its reset, after its
            # tries): no new caller is started in that place before then.
            while len([c for c in callers.values() if not c.done or c.holds()]) < 2 and started < calls:
                caller = Caller(started)
                callers[caller.port] = caller
                started += 1
            pump()
            for caller in list(callers.values()):
                if not caller.done and time.time() - caller.began > patience:
                    caller.done = caller.late = True
                if caller.done and not hasattr(caller, "counted"):
                    caller.counted = True
                    finished += 1
                    why = caller.verdict()
                    if hasattr(caller, "late"):
                        why = f"no end in {patience} seconds ({why or 'all there'})"
                    if why:
                        problem(f"{caller.what}: {why}")
            time.sleep(0.001)
        if stopped:
            time.sleep(0.5)
            return problems + ["the board stopped"], None, printed()
        status = None
        for n in range(2):
            caller = Caller(calls + n, plain=True)
            callers[caller.port] = caller
            end = time.time() + 30
            while not caller.done and time.time() < end and not stopped:
                pump()
                time.sleep(0.001)
            why = caller.verdict() if caller.done else "no end"
            if why:
                problem(f"the last asking of /status: {why}")
            else:
                body = bytes(caller.got)[bytes(caller.got).find(b"\r\n\r\n") + 4:]
                try:
                    status = json.loads(body)
                except ValueError:
                    problem(f"the last /status is not JSON: {body[:40]!r}")
        cut = pool_cut(elf, monitor, folder)
        if status is not None:
            if status.get("pool") != cut:
                problem(f"/status says the pool has {status.get('pool')} bytes cut, the monitor {cut}")
            stack, room = status.get("stack"), status.get("stack_size")
            if not (isinstance(stack, int) and isinstance(room, int) and 0 < stack <= room):
                problem(f"/status says the stack is {stack} of {room}")
    finally:
        qemu.kill()
        link.close()
        server.close()
    if [line for line in lines if line != "ready" and not line.startswith(("Timer", "Warning"))]:
        problems.append("the board printed more than `ready`")
    return problems, cut, printed()


def pool_cut(elf, monitor, folder):
    """How many bytes of its memory pool the board has cut, read from its
    RAM through QEMU's monitor; None where that cannot be read."""
    try:
        names = subprocess.run(["arm-none-eabi-nm", str(elf)], capture_output=True, text=True).stdout.splitlines()
        address = next(int(line.split()[0], 16) for line in names if line.endswith(" zeno_pool_top"))
        talk = socket.socket(socket.AF_UNIX)
        talk.connect(monitor)
        lines = talk.makefile("rw")
        lines.readline()
        lines.write('{"execute": "qmp_capabilities"}\n')
        lines.flush()
        lines.readline()
        saved = os.path.join(folder, "ram")
        lines.write(json.dumps({"execute": "pmemsave", "arguments": {"val": address, "size": 4, "filename": saved}}) + "\n")
        lines.flush()
        lines.readline()
        talk.close()
        time.sleep(0.2)
        return int.from_bytes(open(saved, "rb").read(), "little")
    except (OSError, StopIteration, ValueError):
        return None
