#!/usr/bin/env python3
"""Becomes the program that is named, which can start no other: on macOS by the limit of processes, on Linux by a seccomp filter, as the
limit counts threads there. The product does the same (crates/node/src/alone.rs)."""
import ctypes, os, platform, resource, struct, sys

if sys.platform == "darwin":
    resource.setrlimit(resource.RLIMIT_NPROC, (1, 1))
else:
    ARCH, CLONE, CLONE3, OTHERS = {"x86_64": (0xC000003E, 56, 435, (57, 58)), "aarch64": (0xC00000B7, 220, 435, ())}[platform.machine()]
    ALLOW, ERRNO, KILL = 0x7FFF0000, 0x00050000, 0x80000000
    LOAD, EQ, GE, SET, RET = 0x20, 0x15, 0x35, 0x45, 0x06
    prog = [(LOAD, 0, 0, 4), (EQ, 1, 0, ARCH), (RET, 0, 0, KILL), (LOAD, 0, 0, 0)]
    prog += [(GE, 0, 1, 0x40000000), (RET, 0, 0, ERRNO | 38)]
    prog += [(EQ, 0, 1, CLONE3), (RET, 0, 0, ERRNO | 38)]
    for n in OTHERS:
        prog += [(EQ, 0, 1, n), (RET, 0, 0, ERRNO | 11)]
    # The flags are the first argument on both.
    prog += [(EQ, 0, 3, CLONE), (LOAD, 0, 0, 16), (SET, 1, 0, 0x10000), (RET, 0, 0, ERRNO | 11), (RET, 0, 0, ALLOW)]
    code = ctypes.create_string_buffer(b"".join(struct.pack("HBBI", *i) for i in prog))

    class Prog(ctypes.Structure):
        _fields_ = [("len", ctypes.c_ushort), ("filter", ctypes.c_void_p)]

    libc = ctypes.CDLL(None, use_errno=True)
    zero = ctypes.c_ulong(0)
    assert libc.prctl(38, ctypes.c_ulong(1), zero, zero, zero) == 0, os.strerror(ctypes.get_errno())
    assert libc.prctl(22, ctypes.c_ulong(2), ctypes.byref(Prog(len(prog), ctypes.addressof(code))), zero, zero) == 0, os.strerror(ctypes.get_errno())
os.execvp(sys.argv[1], sys.argv[1:])
