"""DeviceManagement (block 4): list, connect and disconnect the headset's paired hosts.

Verified on QuietComfort Ultra Headphones (product id 0x4066, firmware 1.6.7).
Removing a pairing ([4.3]) is deliberately not implemented.
"""

import time
from collections import namedtuple

from .constants import OP_GET, OP_START, OP_STATUS
from .errors import BmapError, BmapTimeoutError
from .protocol import bmap_packet, parse_all_responses

BLOCK = 4
CONNECT, DISCONNECT, LIST, INFO = 1, 2, 4, 5

FLAG_CONNECTED = 0x01
FLAG_THIS_HOST = 0x02

PairedHost = namedtuple("PairedHost", ["mac", "name", "connected", "this_host"])


def parse_mac(text):
    raw = bytes.fromhex(text.replace(":", ""))
    if len(raw) != 6:
        raise ValueError("not a Bluetooth address: %s" % text)
    return raw


def format_mac(raw):
    return ":".join("%02X" % b for b in raw)


def parse_list(payload):
    """[4.4] STATUS: one leading byte, then one 6-byte address per paired host."""
    return [payload[i:i + 6] for i in range(1, len(payload) - 5, 6)]


def parse_info(payload):
    """[4.5] STATUS: address(6), flags(1), 2 bytes of unknown meaning, name."""
    if len(payload) < 9:
        raise BmapError("short device info reply")
    flags = payload[6]
    return PairedHost(
        mac=format_mac(payload[:6]),
        name=payload[9:].decode("utf-8", "replace").rstrip("\x00"),
        connected=bool(flags & FLAG_CONNECTED),
        this_host=bool(flags & FLAG_THIS_HOST),
    )


class DeviceManager:
    """Works on an already connected BMAP transport."""

    def __init__(self, transport, sleep=time.sleep):
        self._t = transport
        self._sleep = sleep

    def _get(self, func, payload=b"", tries=3):
        for _ in range(tries):
            try:
                data = self._t.send_recv(bmap_packet(BLOCK, func, OP_GET, payload), drain=True)
            except BmapTimeoutError:
                continue
            for r in parse_all_responses(data):
                if (r.fblock, r.func) == (BLOCK, func) and r.op == OP_STATUS:
                    return r.payload
        raise BmapTimeoutError("no answer to [%d.%d]" % (BLOCK, func))

    def hosts(self):
        return [parse_info(self._get(INFO, mac)) for mac in parse_list(self._get(LIST))]

    def _host(self, mac):
        return parse_info(self._get(INFO, parse_mac(mac)))

    def _switch(self, func, payload, mac, connected, polls):
        try:
            self._t.send_recv(bmap_packet(BLOCK, func, OP_START, payload), drain=True)
        except BmapTimeoutError:
            pass  # the state below decides
        for _ in range(polls):
            if self._host(mac).connected == connected:
                return True
            self._sleep(1)
        return False

    def connect(self, mac, polls=12):
        return self._switch(CONNECT, b"\x00" + parse_mac(mac), mac, True, polls)

    def disconnect(self, mac, polls=8):
        if self._host(mac).this_host:
            raise BmapError("refusing to disconnect this computer")
        return self._switch(DISCONNECT, parse_mac(mac), mac, False, polls)

    def solo(self):
        """Disconnect every other host. Returns (disconnected, failed)."""
        done, failed = [], []
        for h in self.hosts():
            if h.connected and not h.this_host:
                (done if self.disconnect(h.mac) else failed).append(h)
        return done, failed
