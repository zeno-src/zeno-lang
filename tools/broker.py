"""The network of examples/mqtt, by frames, for tools/board.py.

The board runs on QEMU's lm3s6965evb behind QEMU's socket network
(`-nic socket`), so every frame it sends comes here, and every frame it
gets is made here. This file is all of its network: the DHCP server and
the router (10.0.2.1), a name server (192.0.2.53) and an MQTT broker
(198.51.100.7, port 1883). The name server and the broker are on other
networks than the board's (10.0.2.0/24), so every frame the board sends
them must go to the router's wire address, and the board must never ask
the wire who has either of them: QEMU's user network cannot show this,
since everything there is on the board's own network.

The name server first answers with another number, cut short and from
another port, a stranger answers with the right number, and then the
right answer comes late, twice; then as a name server
does (an alias, then the address); later not at all. The broker is a TCP
of this file's own, with its own window and largest segment, that may
acknowledge late or in parts, make its window small and shut it with
no acknowledgement of its own to say so, publish as fast as the
board's window lets it, send a packet longer than the board's room,
close, close in the middle of a packet, or say nothing. The lease is
short, so it is renewed while the board tells; at the end a renewal is
refused and a new lease is given.

At the end the board's memory is read through QEMU's monitor: how much
of the memory pool the board has cut, which with no collector is the
most it ever needed at once.

    run(elf, devices) -> (problems, pool_cut, printed)
"""

import os
import socket
import struct
import subprocess
import tempfile
import threading
import time

import page_callers

FIN, SYN, RST, PSH, ACK = 1, 2, 4, 8, 16
EVERYONE = b"\xff" * 6
BOARD_MAC = bytes.fromhex("020000000001")
ROUTER_MAC = bytes.fromhex("52550a000201")
ROUTER = bytes([10, 0, 2, 1])
BOARD = bytes([10, 0, 2, 15])
MASK = bytes([255, 255, 255, 0])
NAMES = bytes([192, 0, 2, 53])
STRANGER = bytes([203, 0, 113, 9])  # not the name server
BROKER = bytes([198, 51, 100, 7])
NAME = "broker.bench.test"
LEASE = 40          # seconds: renewed at half, while the board tells
BROKER_MOST = 1460  # the broker's largest segment, said in its opening
SAID_MOST = 536     # the board says none: what may be sent to it


def ip_frame(to_mac, source, target, protocol, inside):
    ip = struct.pack("!BBHHHBBH4s4s", 0x45, 0, 20 + len(inside), 0x1234, 0x4000, 64, protocol, 0, source, target)
    ip = ip[:10] + struct.pack("!H", page_callers.checksum(ip)) + ip[12:]
    return to_mac + ROUTER_MAC + b"\x08\x00" + ip + inside


def udp_frame(to_mac, source, source_port, target, target_port, data):
    return ip_frame(to_mac, source, target, 17, struct.pack("!HHHH", source_port, target_port, 8 + len(data), 0) + data)


def dns_name(data, at):
    """The name at `at` in a question, and where it ends."""
    parts = []
    while at < len(data) and data[at]:
        parts.append(data[at + 1:at + 1 + data[at]].decode(errors="replace"))
        at += 1 + data[at]
    return ".".join(parts), at + 1


def run(elf, devices=()):
    """Run examples/mqtt built in `elf` against this network: (the
    problems seen, how many bytes of the pool were cut, what the board
    printed)."""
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

    def problem(text):
        if text not in problems:
            problems.append(text)

    def send(frame):
        frame += b"\0" * max(0, 60 - len(frame))
        try:
            link.sendall(struct.pack("!I", len(frame)) + frame)
        except OSError:
            problem("QEMU stopped")

    timers = []

    def later(delay, what):
        timers.append((time.time() + delay, what))

    # What the network does now; the checks below change it.
    mode = {"names": "tricky", "acks": "now", "window": 8192, "mqtt": "kind", "refuse": False}
    names_asked = []
    leases = []         # (kind sent, time)
    told = []           # (n, mv, sure, again) of each reading, in the order they came
    calls = []          # the time of each opening
    pubacks = []        # the numbers the board acknowledged

    class Connection:
        def __init__(self, port, theirs, now):
            self.port = port
            self.wanted = (theirs + 1) & 0xFFFFFFFF   # their next byte
            self.mine = (0xFFFFFFFF - 3000 - 1000 * len(calls)) & 0xFFFFFFFF  # numbers that pass 2^32 soon
            self.taken = self.mine + 1                # what they have of mine
            self.out = b""                            # mine not yet taken by them, from `taken`
            self.flown = 0                            # of `out`, how much was sent
            self.their_window = 0
            self.came = b""
            self.edge = None                          # the last byte my window let them send
            self.shut = False                         # the window said was 0: a probe may come
            self.data_at = 0                          # when data last came
            self.closing = False
            self.fin_sent = False
            self.ended = False
            self.gone = False
            self.since = now
            self.owed = 0                             # bytes taken and not yet acknowledged

        def segment(self, flags, sequence, data=b"", options=b""):
            words = 5 + len(options) // 4
            window = mode["window"]
            tcp = struct.pack("!HHIIBBHHH", 1883, self.port, sequence & 0xFFFFFFFF, self.wanted, words << 4, flags, window, 0, 0) + options + data
            total = page_callers.checksum(BROKER + BOARD + struct.pack("!BBH", 0, 6, len(tcp)) + tcp)
            tcp = tcp[:16] + struct.pack("!H", total) + tcp[18:]
            if flags & ACK:
                self.edge = (self.wanted + window) & 0xFFFFFFFF
                self.shut = window == 0
                self.owed = 0
            send(ip_frame(BOARD_MAC, BROKER, BOARD, 6, tcp))

        def ack(self):
            self.segment(ACK, self.taken + self.flown)

        def pump(self, now):
            """Sends what of `out` the board's window and largest segment let."""
            while not self.gone:
                room = self.their_window - self.flown
                count = min(len(self.out) - self.flown, SAID_MOST, room)
                if count <= 0:
                    break
                self.segment(ACK | PSH, self.taken + self.flown, self.out[self.flown:self.flown + count])
                self.flown += count
                self.since = now
            if self.closing and not self.fin_sent and self.flown == len(self.out):
                self.segment(ACK | FIN, self.taken + len(self.out))
                self.fin_sent = True

        def write(self, data, now):
            self.out += data
            self.pump(now)

    broker = {"now": None}

    def mqtt_said(data):
        size, at, shift = 0, 1, 0
        while at < len(data):
            size |= (data[at] & 0x7F) << shift
            shift += 7
            at += 1
            if not data[at - 1] & 0x80:
                return at + size, at
        return None, None

    def hear_mqtt(connection, now):
        while True:
            size, at = mqtt_said(connection.came)
            if size is None or size > len(connection.came):
                return
            packet, connection.came = connection.came[:size], connection.came[size:]
            kind = packet[0] >> 4
            if kind == 1:
                connection.write(b"\x20\x02\x00\x00", now)
                calls.append(("connect", packet[at:at + 12], now))
            elif kind == 8:
                connection.write(b"\x90\x03" + packet[at:at + 2] + b"\x00", now)
            elif kind == 3:
                n = struct.unpack("!H", packet[at:at + 2])[0]
                topic = packet[at + 2:at + 2 + n]
                rest = packet[at + 2 + n:]
                sure = bool(packet[0] & 0x06)
                if sure:
                    number, rest = rest[:2], rest[2:]
                    if mode["mqtt"] not in ("forgets", "silent"):
                        connection.write(b"\x40\x02" + number, now)
                if topic != b"bench/a/mv":
                    problem(f"a PUBLISH to {topic!r}")
                try:
                    text = rest.decode()
                    reading = int(text.split('"n":')[1].split(",")[0]), int(text.split('"mv":')[1].rstrip("}"))
                except (ValueError, IndexError):
                    problem(f"a reading that is not one: {rest[:40]!r}")
                    continue
                told.append((reading[0], reading[1], sure, bool(packet[0] & 0x08)))
            elif kind == 4:
                pubacks.append(struct.unpack("!H", packet[at:at + 2])[0])
            elif kind == 12:
                if mode["mqtt"] != "silent":
                    connection.write(b"\xd0\x00", now)
            elif kind == 14:
                pass
            else:
                problem(f"a packet of kind {kind} from the board")
            if mode["mqtt"] == "closes":
                mode["mqtt"] = "kind"
                connection.closing = True
                connection.pump(now)

    def tcp(frame, ip_end, now):
        start = 34
        source, target, sequence, acknowledged, words, flags, window = struct.unpack("!HHIIBBH", frame[start:start + 16])
        data = frame[start + (words >> 4) * 4:ip_end]
        if target != 1883:
            problem(f"TCP to port {target}")
            return
        connection = broker["now"]
        if flags & SYN:
            if words >> 4 != 5:
                problem("the board's opening says options")
            if connection is None or connection.gone or connection.port != source:
                connection = Connection(source, sequence, now)
                broker["now"] = connection
                calls.append(("open", None, now))
            connection.their_window = window
            connection.segment(SYN | ACK, connection.mine, options=struct.pack("!BBH", 2, 4, BROKER_MOST))
            return
        if connection is None or connection.gone or connection.port != source:
            return
        if flags & RST:
            connection.gone = True
            return
        if flags & ACK:
            has = (acknowledged - connection.taken) & 0xFFFFFFFF
            if 0 < has <= connection.flown + (1 if connection.fin_sent else 0):
                connection.since = now
                fin_taken = has > connection.flown
                data_taken = min(has, connection.flown)
                connection.out = connection.out[data_taken:]
                connection.flown -= data_taken
                connection.taken = (connection.taken + data_taken) & 0xFFFFFFFF
                if fin_taken and connection.ended:
                    connection.gone = True
            if has <= connection.flown + 1:
                connection.their_window = window
        if data:
            if len(data) > BROKER_MOST:
                problem(f"a segment of {len(data)} bytes, past the broker's largest")
            # Past the window said, only a probe into a shut one: what
            # waited, sent again after a second. Neither is taken.
            past = ((sequence + len(data) - connection.edge) & 0xFFFFFFFF) < 0x40000000 and (sequence + len(data)) & 0xFFFFFFFF != connection.edge
            probe = connection.shut and sequence == connection.wanted and now - connection.data_at > 0.8
            connection.data_at = now
            if past and not probe:
                problem("bytes past the broker's window")
            had = (connection.wanted - sequence) & 0xFFFFFFFF
            if not past and had < 0x40000000 and had < len(data):
                fresh = data[had:]
                connection.came += fresh
                connection.wanted = (connection.wanted + len(fresh)) & 0xFFFFFFFF
                connection.owed += len(fresh)
                hear_mqtt(connection, now)
            if mode["acks"] == "now":
                connection.ack()
            elif mode["acks"] == "late":
                later(0.3, lambda c=connection: c.ack() if c.owed else None)
            elif mode["acks"] == "parts":
                if connection.owed > 1:
                    keep = connection.wanted
                    connection.wanted = (keep - connection.owed // 2) & 0xFFFFFFFF
                    connection.segment(ACK, connection.taken + connection.flown)
                    connection.wanted = keep
                    connection.owed = 1
                later(0.2, lambda c=connection: c.ack() if c.owed else None)
        if flags & FIN:
            if not connection.ended:
                connection.wanted = (connection.wanted + 1) & 0xFFFFFFFF
                connection.ended = True
            connection.ack()
            if connection.fin_sent and connection.flown == len(connection.out):
                connection.gone = True
        connection.pump(now)

    def dhcp(frame, ip_end, now):
        bootp = frame[42:ip_end]
        if len(bootp) < 240:
            problem("a DHCP message cut short")
            return
        xid = bootp[4:8]
        options = bootp[240:]
        kind, at = None, 0
        while at + 1 < len(options) and options[at] != 255:
            if options[at] == 0:
                at += 1
                continue
            if options[at] == 53:
                kind = options[at + 2]
            if options[at] == 55 and 6 not in options[at + 2:at + 2 + options[at + 1]]:
                problem("the board does not ask for the name server")
            at += 2 + options[at + 1]
        if kind == 1:
            answer = 2
        elif kind == 3:
            answer = 6 if mode["refuse"] else 5
            mode["refuse"] = False
        else:
            return
        leases.append((answer, now))
        reply = struct.pack("!BBBB4sHH4s4s4s4s16s64s128sI", 2, 1, 6, 0, xid, 0, 0x8000, b"\0" * 4, BOARD, ROUTER, b"\0" * 4,
                            BOARD_MAC + b"\0" * 10, b"\0" * 64, b"\0" * 128, 0x63825363)
        reply += bytes([53, 1, answer, 54, 4]) + ROUTER
        if answer != 6:
            reply += bytes([51, 4]) + struct.pack("!I", LEASE) + bytes([1, 4]) + MASK + bytes([3, 4]) + ROUTER + bytes([6, 8]) + NAMES + bytes([192, 0, 2, 54])
        reply += bytes([255])
        send(udp_frame(EVERYONE, ROUTER, 67, bytes([255, 255, 255, 255]), 68, reply))

    def names(frame, ip_end, now):
        source_port = struct.unpack("!H", frame[34:36])[0]
        question = frame[42:ip_end]
        name, end = dns_name(question, 12)
        names_asked.append((name, now))
        asked = question[12:end + 4]

        def answer(ident=question[:2], port=53, cut=0, source=NAMES, address=BROKER):
            head = ident + (b"\x81\x80" if name == NAME else b"\x81\x83")
            if name == NAME:
                alias = b"\x02mq\xc0\x13"
                body = struct.pack("!HHHH", 1, 2, 0, 0) + asked
                body += b"\xc0\x0c" + struct.pack("!HHIH", 5, 1, 60, len(alias)) + alias
                body += b"\xc0" + bytes([len(asked) + 12 + 5]) + struct.pack("!HHIH", 1, 1, 60, 4) + address
            else:
                body = struct.pack("!HHHH", 1, 0, 0, 0) + asked
            data = head + body
            if cut:
                data = data[:-cut]
            send(udp_frame(BOARD_MAC, source, port, BOARD, source_port, data))

        if mode["names"] == "silent":
            return
        if mode["names"] == "tricky":
            # another number, cut short, from another port, from
            # another address with the right number: none of them an
            # answer; then the right one, late, and again
            mode["names"] = "late"
            answer(ident=bytes([question[0] ^ 0x55, question[1]]))
            answer(cut=3)
            answer(port=54)
            answer(source=STRANGER, address=bytes([203, 0, 113, 99]))
            return
        if mode["names"] == "late":
            mode["names"] = "answer"
            later(0.6, answer)
            later(0.7, answer)
            return
        answer()

    def take(frame, now):
        if len(frame) < 14:
            return
        kind = frame[12:14]
        if kind == b"\x08\x06":
            operation = struct.unpack("!H", frame[20:22])[0]
            asked = frame[38:42]
            if operation == 1:
                if asked != ROUTER:
                    problem(f"the board asked the wire who has {'.'.join(str(b) for b in asked)}")
                    return
                send(EVERYONE[:0] + BOARD_MAC + ROUTER_MAC + b"\x08\x06" + struct.pack("!HHBBH", 1, 0x0800, 6, 4, 2) + ROUTER_MAC + ROUTER + BOARD_MAC + frame[28:32])
            return
        if kind != b"\x08\x00" or len(frame) < 34:
            return
        ip_end = 14 + struct.unpack("!H", frame[16:18])[0]
        protocol = frame[23]
        source, target = frame[26:30], frame[30:34]
        to_mac = frame[0:6]
        if protocol == 17 and struct.unpack("!H", frame[36:38])[0] == 67:
            if to_mac != EVERYONE:
                problem("a DHCP message not to everyone")
            dhcp(frame, ip_end, now)
            return
        if to_mac != ROUTER_MAC:
            problem(f"a frame to {'.'.join(str(b) for b in target)} not to the router's wire address")
            return
        if source != BOARD:
            problem(f"a frame from {'.'.join(str(b) for b in source)}")
        if protocol == 17 and target == NAMES and struct.unpack("!H", frame[36:38])[0] == 53:
            names(frame, ip_end, now)
        elif protocol == 6 and target == BROKER:
            tcp(frame, ip_end, now)
        else:
            problem(f"a frame of protocol {protocol} to {'.'.join(str(b) for b in target)}")

    def go(seconds, done=lambda: False):
        """Runs the network for at most `seconds`, or until `done()`."""
        end = time.time() + seconds
        while time.time() < end and qemu.poll() is None:
            now = time.time()
            with lock:
                waiting = frames[:]
                frames.clear()
            for frame in waiting:
                take(frame, now)
            for timer in [t for t in timers if t[0] <= now]:
                timers.remove(timer)
                timer[1]()
            connection = broker["now"]
            if connection is not None and not connection.gone:
                # what the board did not take in a second goes again
                if connection.flown and now - connection.since > 1:
                    connection.flown = 0
                    connection.since = now
                    connection.pump(now)
            if done():
                return True
            time.sleep(0.005)
        return done()

    def check(name, good):
        if not good:
            problem(name)

    def readings():
        return [r for r in told if not r[3]]

    def in_order(since):
        """The readings since `since` came each once, each after the one before."""
        numbers = [r[0] for r in readings()[since:]]
        return numbers == list(range(numbers[0], numbers[0] + len(numbers))) if numbers else False

    def publish(topic, payload, sure=False, ident=0):
        rest = struct.pack("!H", len(topic)) + topic + (struct.pack("!H", ident) if sure else b"") + payload
        length, size = b"", len(rest)
        while True:
            byte, size = size % 128, size // 128
            length += bytes([byte | (0x80 if size else 0)])
            if not size:
                break
        return bytes([0x32 if sure else 0x30]) + length + rest

    def tells_on(after_lines, seconds):
        return go(seconds, lambda: lines.count("telling") > after_lines and len(readings()) > 0)

    try:
        check("no address and name server by DHCP", go(20, lambda: "I am 10.0.2.15, names by 192.0.2.53" in lines))
        check("the broker's name not asked and answered, through the router", go(15, lambda: f"{NAME} is 198.51.100.7" in lines))
        go(1.5)
        check("the name taken more than once, or from another than the name server", lines.count(f"{NAME} is 198.51.100.7") == 1 and len([c for c in calls if c[0] == "open"]) == 1 and not any("203.0.113.99" in line for line in lines))
        check("no CONNECT of MQTT 3.1.1, a clean session, keep 10", go(10, lambda: any(c[0] == "connect" for c in calls)) and
              [c for c in calls if c[0] == "connect"][0][1] == b"\x00\x04MQTT\x04\x02\x00\x0a\x00\x07bench-a"[:12])
        check("no `telling`", go(10, lambda: "telling" in lines))
        if problems:
            return problems, None, printed()
        check("no 30 readings", go(15, lambda: len(readings()) >= 30))
        first = readings()[:30]
        check("the first reading is not n 1 at the setpoint", first[0][:2] == (1, 11999))
        check("readings not each once, in order, every tenth to be acknowledged", in_order(0) and [r[2] for r in first] == [n % 10 == 9 for n in range(30)])
        # a setpoint in two pieces, and one that is not a number, to be acknowledged
        connection = broker["now"]
        plain = publish(b"bench/a/set", b"11500")
        connection.write(plain[:7], time.time())
        go(0.1)
        connection.write(plain[7:] + publish(b"bench/a/set", b"11x0", True, 7), time.time())
        check("a setpoint in two pieces not taken", go(5, lambda: "set to 11500" in lines))
        check("what is not a number not said, or its PUBLISH not acknowledged", go(5, lambda: "not a number: 11x0" in lines and 7 in pubacks))
        # a broker that acknowledges late, then in parts
        count = len(readings())
        mode["acks"] = "late"
        go(3)
        mode["acks"] = "parts"
        go(3)
        mode["acks"] = "now"
        go(1)
        check("readings lost or twice with acknowledgements late or in parts", len(readings()) > count + 20 and in_order(count))
        # a window of 100, then a shut one, then open again
        count = len(readings())
        # (each said only with what the broker acknowledges next, as a
        # TCP does: the board learns it from an acknowledgement of all
        # it sent, and of a shut window that opens, from its probe)
        mode["window"] = 100
        go(2)
        mode["window"] = 0
        go(3)
        mode["window"] = 8192
        go(3)
        check("readings lost or twice through a small and a shut window", len(readings()) > count + 25 and in_order(count))
        # the broker publishes as fast as the board's window lets it
        count = len(readings())
        flood = publish(b"bench/a/set", b"11400")
        end = time.time() + 5
        while time.time() < end and not broker["now"].gone:
            connection = broker["now"]
            if len(connection.out) < 4096:
                connection.write(flood * 50, time.time())
            go(0.02)
        check("setpoints sent as fast as the window lets not taken", go(5, lambda: lines[-1:] == ["set to 11400"] or "set to 11400" in lines[-3:]))
        check("readings stopped while setpoints flooded in", len(readings()) > count + 15 and in_order(count))
        # a packet longer than the board's room, then a setpoint
        broker["now"].write(publish(b"bench/a/set", b"9" * 2000) + publish(b"bench/a/set", b"11300"), time.time())
        check("a packet longer than the room not passed over and said", go(8, lambda: any("is longer than the room: passed over" in line for line in lines) and "set to 11300" in lines))
        # a PUBACK that never comes: the reading again, marked so
        mode["mqtt"] = "forgets"
        check("a reading not acknowledged not sent again, marked", go(8, lambda: any(r[3] for r in told)))
        mode["mqtt"] = "kind"
        # the broker closes: the board says so, asks the name again, calls again
        tellings, asked = lines.count("telling"), len(names_asked)
        mode["mqtt"] = "closes"
        check("a broker that closed not said, or not called again by name", go(15, lambda: "the broker closed" in lines and len(names_asked) > asked) and tells_on(tellings, 10))
        # the broker closes in the middle of a packet
        tellings = lines.count("telling")
        connection = broker["now"]
        connection.write(publish(b"bench/a/set", b"11200")[:6], time.time())
        connection.closing = True
        connection.pump(time.time())
        check("a close in the middle of a packet not followed by a new call", go(15, lambda: lines.count("the broker closed") >= 2) and tells_on(tellings, 10))
        # a broker that says nothing: pinged, given up, called again
        tellings = lines.count("telling")
        mode["mqtt"] = "silent"
        check("a silent broker not given up", go(40, lambda: "the broker is silent" in lines))
        mode["mqtt"] = "kind"
        check("no new call after a silent broker", tells_on(tellings, 15))
        # a name server that says nothing, then answers again
        tellings = lines.count("telling")
        mode["names"] = "silent"
        mode["mqtt"] = "closes"
        check("a silent name server not said", go(25, lambda: any("the name server does not answer" in line for line in lines)))
        mode["names"] = "answer"
        check("no new call when the name server answers again", tells_on(tellings, 15))
        # renewals are taken while it tells; then one is refused
        check("the lease not renewed", go(LEASE, lambda: len([l for l in leases if l[0] == 5]) >= 3))
        tellings = lines.count("telling")
        mode["refuse"] = True
        check("a lost lease not said", go(LEASE, lambda: "the lease was lost" in lines))
        check("no new call on the next lease", tells_on(tellings, 20))
        cut = page_callers.pool_cut(elf, monitor, folder)
        if cut is None:
            problem("the pool could not be read")
        return problems, cut, printed()
    finally:
        qemu.kill()
        link.close()
