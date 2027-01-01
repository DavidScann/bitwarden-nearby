#!/usr/bin/python3
"""A one-shot test host. Only accept the fixture's two fixed messages."""
import json
import os
from pathlib import Path
import struct
import sys


def expect(message):
    length, = struct.unpack("=I", sys.stdin.buffer.read(4))
    if length > 100 or json.loads(sys.stdin.buffer.read(length)) != message:
        raise ValueError("Unexpected echo request")


if sys.argv[2:] != ["nearby-test@example.invalid"]:
    raise SystemExit("Unexpected test extension")
expect("test message")
reply = b'"test reply"'
sys.stdout.buffer.write(struct.pack("=I", len(reply)) + reply)
sys.stdout.buffer.flush()
expect("test complete")
Path(os.environ["ECHO_RECEIPT"]).touch()
