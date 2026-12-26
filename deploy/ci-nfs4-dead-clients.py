#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""NFSv4 clients that go away without a goodbye (#1166), against the container's NFS export.

  deploy/ci-nfs4-dead-clients.py HOST PORT PATH [--mode kill|stall|idle] [--clients 600] [--at-once 12] [--after-lease 75]

Each client is a process with an NFSv4.0 client of its own, in user space, as libnfs (Kodi, VLC) is
one: it sets up its client id, opens the track PATH (below the server's root, for example
"sacd/disc/Stereo/01.dsf") and reads it with several requests on the way. `kill` ends each with
SIGKILL at a random moment. `stall` stops them all (SIGSTOP), so that the server's replies fill the
connections, and kills them at the end. `idle` has clients that open the track, say nothing until
their lease has run out, and then close it: eight, over 4 s, so that most of them come before
the server has cleaned them up (NFS-Ganesha up to 14.1 then locks a mutex twice in one thread and
serves nobody any more). In between, and once more when the leases have run out
(60 s, and the server looks every 10 s), a new client must mount, open and read within 15 s.
"""
import argparse
import os
import random
import signal
import socket
import struct
import sys
import time

SETCLIENTID, SETCLIENTID_CONFIRM, PUTROOTFH, PUTFH, LOOKUP, GETFH = 35, 36, 24, 22, 15, 10
GETATTR, OPEN, OPEN_CONFIRM, READ, CLOSE = 9, 18, 20, 25, 4
CHUNK = 262144


def opaque(b):
    return struct.pack(">I", len(b)) + b + b"\0" * (-len(b) % 4)


class Refused(OSError):
    """The server answered, with an error status."""


class Reply:
    def __init__(self, data):
        self.data, self.at = data, 0

    def u32(self):
        return struct.unpack(">I", self.raw(4))[0]

    def raw(self, n):
        out = self.data[self.at:self.at + n]
        if len(out) != n:
            raise OSError("short reply")
        self.at += n
        return out

    def opaque(self):
        n = self.u32()
        out = self.raw(n)
        self.raw(-n % 4)
        return out


class Client:
    def __init__(self, host, port, timeout):
        self.sock = socket.create_connection((host, port), timeout)
        self.xid = random.getrandbits(31)

    def send(self, *ops):
        self.xid += 1
        cred = struct.pack(">I", 0) + opaque(b"ci") + struct.pack(">III", 0, 0, 0)
        body = struct.pack(">6I", self.xid, 0, 2, 100003, 4, 1) + struct.pack(">I", 1) + opaque(cred)
        body += struct.pack(">II", 0, 0) + opaque(b"") + struct.pack(">II", 0, len(ops))
        body += b"".join(struct.pack(">I", op) + args for op, args in ops)
        self.sock.sendall(struct.pack(">I", 0x80000000 | len(body)) + body)

    def exactly(self, n):
        out = bytearray()
        while len(out) < n:
            part = self.sock.recv(min(n - len(out), 1 << 20))
            if not part:
                raise OSError("the server closed the connection")
            out += part
        return bytes(out)

    def receive(self):
        """The reply after the COMPOUND's own status, tag and count; an error status raises."""
        data, last = b"", False
        while not last:
            mark = struct.unpack(">I", self.exactly(4))[0]
            last = bool(mark & 0x80000000)
            data += self.exactly(mark & 0x7FFFFFFF)
        r = Reply(data)
        r.raw(12)  # xid, reply, accepted
        r.u32()
        r.opaque()
        if r.u32():
            raise OSError("the call was not accepted")
        status = r.u32()
        if status:
            r.opaque()
            raise Refused(f"NFSv4 status {status} at operation {r.u32()} of the call")
        r.opaque()
        r.u32()
        return r

    def call(self, *ops):
        self.send(*ops)
        return self.receive()

    def mount(self):
        name = b"sacdfs-ci %d %d" % (os.getpid(), random.getrandbits(60))
        r = self.call((SETCLIENTID, os.urandom(8) + opaque(name) + struct.pack(">I", 0x40000000)
                       + opaque(b"tcp") + opaque(b"0.0.0.0.0.0") + struct.pack(">I", 1)))
        r.raw(8)
        self.id = r.raw(8)
        self.call((SETCLIENTID_CONFIRM, self.id + r.raw(8)))

    def open(self, path):
        *folders, name = path.encode().split(b"/")
        walk = [(PUTROOTFH, b"")] + [(LOOKUP, opaque(f)) for f in folders]
        r = self.call(*walk, (GETATTR, struct.pack(">II", 1, 1 << 4)),
                      (OPEN, struct.pack(">III", 0, 1, 0) + self.id + opaque(b"owner") + struct.pack(">II", 0, 0) + opaque(name)),
                      (GETFH, b""))
        r.raw(8 * len(walk) + 8)
        r.raw(4 * r.u32())
        r.opaque()
        r.raw(8)  # OPEN and its status
        self.state = r.raw(16)
        r.raw(20)
        flags = r.u32()
        r.raw(4 * r.u32())
        if r.u32():
            raise OSError("a delegation on a read-only export")
        r.raw(8)
        self.file = r.opaque()
        if flags & 2:
            r = self.call((PUTFH, opaque(self.file)), (OPEN_CONFIRM, self.state + struct.pack(">I", 1)))
            r.raw(16)
            self.state = r.raw(16)

    def ask(self, offset):
        self.send((PUTFH, opaque(self.file)), (READ, self.state + struct.pack(">QI", offset, CHUNK)))

    def data(self):
        r = self.receive()
        r.raw(16)
        eof = r.u32()
        return r.opaque(), eof

    def close(self):
        self.call((PUTFH, opaque(self.file)), (CLOSE, struct.pack(">I", 2) + self.state))
        self.sock.close()


def reader(a, on_the_way):
    """A client that reads until it is killed."""
    c = Client(a.host, a.port, None)
    c.mount()
    c.open(a.path)
    offset = 0
    for _ in range(on_the_way):
        c.ask(offset)
        offset += CHUNK
    while True:
        _, eof = c.data()
        offset = 0 if eof else offset + CHUNK
        c.ask(offset)


def start(a, on_the_way):
    pid = os.fork()
    if pid:
        return pid
    try:
        reader(a, on_the_way)
    except OSError as e:
        print(f"a client failed by itself: {e}", flush=True)
    finally:
        os._exit(1)


def fresh(a, when):
    t = time.monotonic()
    try:
        c = Client(a.host, a.port, 15)
        c.mount()
        c.open(a.path)
        c.ask(0)
        got = len(c.data()[0])
        c.close()
    except OSError as e:
        sys.exit(f"FAIL {when}: a new client gets no file: {e or type(e).__name__} ({time.monotonic() - t:.1f} s)")
    if not got:
        sys.exit(f"FAIL {when}: a new client read nothing")
    print(f"{when}: a new client mounted and read in {(time.monotonic() - t) * 1000:.0f} ms", flush=True)


def idle(a):
    """Clients that close their file one second after the end of their lease."""
    clients = []
    for _ in range(8):
        c = Client(a.host, a.port, 15)
        c.mount()
        c.open(a.path)
        clients.append((c, time.monotonic()))
        time.sleep(0.5)
    answers = {}
    for n, (c, opened) in enumerate(clients, 1):
        time.sleep(max(0, opened + a.lease + 1 - time.monotonic()))
        try:
            c.close()
            answer = "closed"
        except Refused as e:
            answer = str(e)
        except OSError as e:
            print(f"client {n} got no answer to its CLOSE after the lease: {e or type(e).__name__}", flush=True)
            fresh(a, "after a CLOSE without an answer")
            sys.exit("FAIL: a CLOSE after the lease was not answered")
        answers[answer] = answers.get(answer, 0) + 1
    print(f"CLOSE after the lease: {answers}", flush=True)
    fresh(a, "after 8 late CLOSEs")


def end(pids):
    """Kills the clients; the number that had ended before."""
    for pid in pids:
        os.kill(pid, signal.SIGKILL)
    return sum(1 for pid in pids if not os.WIFSIGNALED(os.waitpid(pid, 0)[1]))


def main():
    p = argparse.ArgumentParser()
    p.add_argument("host")
    p.add_argument("port", type=int)
    p.add_argument("path")
    p.add_argument("--mode", choices=("kill", "stall", "idle"), default="kill")
    p.add_argument("--clients", type=int, default=600)
    p.add_argument("--at-once", type=int, default=12)
    p.add_argument("--lease", type=int, default=60)
    p.add_argument("--after-lease", type=int, default=75)
    a = p.parse_args()
    fresh(a, "at the start")
    if a.mode == "idle":
        return idle(a)
    failed, done, shown = 0, 0, 0
    stopped = []
    while done < a.clients:
        pids = [start(a, random.choice((1, 4, 32))) for _ in range(a.at_once)]
        done += len(pids)
        if a.mode == "stall":
            time.sleep(0.2)
            for pid in pids:
                os.kill(pid, signal.SIGSTOP)
            stopped += pids
        else:
            time.sleep(random.uniform(0.002, 0.25))
            failed += end(pids)
        if done - shown >= a.clients / 6:
            shown = done
            fresh(a, f"after {done} clients ({a.mode})")
    if stopped:
        time.sleep(a.after_lease)
        fresh(a, "with the stopped clients' leases over")
        failed += end(stopped)
        fresh(a, "after they were killed")
    if failed:
        sys.exit(f"FAIL: {failed} of {done} clients ended before they were killed")
    if not stopped:
        time.sleep(a.after_lease)
        fresh(a, "with the leases over")


if __name__ == "__main__":
    main()
