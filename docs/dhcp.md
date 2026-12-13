# An address by DHCP: `examples/dhcp/`

[`examples/dhcp/`](../examples/dhcp/) is a board that starts with no
address and asks the network for one. It runs on the board of
[`examples/net`](net.md), and once it has an address it answers ARP,
ping and UDP echo there. It is new in 0.33 (decision 94.1).

```text
zeno test examples/dhcp                                            # the server's answers made in the test
zeno build --board boards/lm3s6965evb examples/dhcp/main.zeno
python3 tools/board.py --only examples/dhcp --board lm3s6965evb    # on QEMU, behind QEMU's own DHCP server
```

## The files

| file | what it is |
|---|---|
| `zeno.package` | `needs net in "../net"`: the frames and the Ethernet of `examples/net` |
| `dhcp.zeno` | the 240 bytes of a DHCP message as a packed class, the lease, and the steps |
| `main.zeno` | the firmware: each frame goes to `dhcp`, and once there is an address to `net` |
| `tests.zeno` | the server's answers, made in the test |

## The steps

The board sends a DISCOVER to everyone. It takes the first OFFER and
asks for that address with a REQUEST, and it has the address when the
ACK comes. At half the time the address was given for, it asks again.
A message that nobody answers is sent again after 2 s, after 4 s, and
then every 8 s. Three things start it over with a new DISCOVER and a
new number for the question:

- a REQUEST sent four times with no answer;
- a refusal (NAK);
- a lease that ran out while it was asking again.

An answer to an older question, or to another board's, is not taken.

The options are read in a loop, up to where the UDP length says the
message ends: the kind of message (53), the server (54), the time
(51), the mask (1), the router (3) and, since 0.41, the name server
(6), the first one where several are given (`lease.names`; it asks for
it in option 55, decision 102.2).

```zeno
while at < end and frame[at] != 255 {
    ...
}
```

With no collector, the lease is a `let` at the top of `dhcp.zeno`, so
its addresses are changed where they are, with `put`:
`lease.ip.put(0, bootp.yours)`.

## What it does not do

- It does not ask whether the address it was offered is already taken
  (no ARP probe), and it never gives the address back (no RELEASE).
- It asks again at half the time by broadcast, not by a message to the
  server alone. When the server says nothing, it does not turn to the
  other servers at 7/8 of the time.
- It reads only the options 1, 3, 6, 51, 53 and 54.
- Its UDP has no checksum, which IPv4 allows.
- A lease of 0xFFFFFFFF seconds means "for ever" in DHCP. Here it is
  asked again after about 68 years.
- The mask and the router are kept, but nothing is sent beyond the
  board's own network.

## On QEMU

`tools/board.py` starts QEMU's `lm3s6965evb` behind QEMU's own network
(`-nic user,hostfwd=udp:127.0.0.1:N-10.0.2.15:7`). QEMU's DHCP server
answers, and the board must print

```text
I am 10.0.2.15 for 86400 s, by 10.0.2.2
```

and then send back 50 UDP echoes at that address. The check runs as
fast as QEMU goes and at the chip's speed (`-icount shift=5,align=on`).
A QEMU with no user network leaves this check out and says so.

## Things to try

- Print the router and the mask too.
- Ask for the address the board had before (option 50 in the DISCOVER).
- Give the address back (a RELEASE) before the board starts again.
