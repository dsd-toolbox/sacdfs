#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""A stand-in NFSv4 server for deploy/test-healthcheck.sh: takes one connection, reads one call, which
must be exactly the health check's, and then does what MODE says. "serve" answers one connection after another.

  deploy/ci-nfs4-stand-in.py answer|serve|refuse|denied|silent|close SHARE     # prints its port
"""
import socket
import struct
import sys
import time


def opaque(b):
    return struct.pack(">I", len(b)) + b + b"\0" * (-len(b) % 4)


def words(*w):
    return struct.pack(f">{len(w)}I", *w)


mode, share = sys.argv[1], sys.argv[2].encode()
want = (words(0x5ACDF5, 0, 2, 100003, 4, 1)                              # the RPC call
        + words(1) + opaque(words(0, 0, 65534, 65534, 0)) + words(0, 0)  # AUTH_SYS, no verifier
        + opaque(b"") + words(0, 4)                                      # tag, minor version, operations
        + words(35, 0, 1) + opaque(b"sacdfs-container") + words(0) + opaque(b"tcp") + opaque(b"0.0.0.0.0.0") + words(0)
        + words(24) + words(15) + opaque(share) + words(9, 1, 2))
listener = socket.create_server(("127.0.0.1", 0))
print(listener.getsockname()[1], flush=True)
while True:
    conn = listener.accept()[0]
    stream = conn.makefile("rwb")
    mark = struct.unpack(">I", stream.read(4))[0]
    if mark != 0x80000000 | len(want) or stream.read(len(want)) != want:
        sys.exit("not the call that was expected")
    if mode == "silent":
        time.sleep(60)
    if mode != "close":
        accepted = words(1, 13) if mode == "denied" else words(0, 0, 0, 0)  # denied: AUTH_ERROR
        status = 13 if mode == "refuse" else 0  # NFS4ERR_ACCESS
        reply = words(0x5ACDF5, 1) + accepted + words(status) + opaque(b"") + words(0) + bytes(100)
        stream.write(words(0x80000000 | len(reply)) + reply)
        stream.flush()
    stream.close()
    conn.close()
    if mode != "serve":
        break
