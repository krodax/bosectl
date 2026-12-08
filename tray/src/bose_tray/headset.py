"""Find the connected Bose headset and run one operation on it."""
import contextlib
import fcntl
import os
import subprocess
import time

from pybmap import FALLBACK_RETRYABLE_ERRNOS, RETRYABLE_ERRNOS, _connect_with_retry
from pybmap.constants import OP_GET, OP_STATUS
from pybmap.device_management import DeviceManager
from pybmap.errors import BmapError
from pybmap.protocol import bmap_packet, parse_all_responses

CHANNELS = (2, 8, 9)


class NoHeadset(Exception):
    pass


def _bt(*args):
    return subprocess.run(["bluetoothctl", *args], capture_output=True, text=True, timeout=10).stdout


def find_headset():
    """(address, name) of a connected Bluetooth device with Bose's vendor id."""
    for line in _bt("devices", "Connected").splitlines():
        parts = line.split(maxsplit=2)
        if len(parts) >= 2 and parts[0] == "Device" and "bluetooth:v009Ep" in _bt("info", parts[1]):
            return parts[1], parts[2] if len(parts) > 2 else parts[1]
    raise NoHeadset("no connected Bose headset")


def battery(transport):
    for r in parse_all_responses(transport.send_recv(bmap_packet(2, 2, OP_GET), drain=True)):
        if (r.fblock, r.func, r.op) == (2, 2, OP_STATUS) and r.payload:
            return r.payload[0]
    return None


@contextlib.contextmanager
def session():
    """Yields (name, transport, DeviceManager). One user of the channel at a time."""
    mac, name = find_headset()
    lock_path = os.path.join(os.environ.get("XDG_RUNTIME_DIR", "/tmp"), "bose-headset.lock")
    with open(lock_path, "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        error = None
        for i, channel in enumerate(CHANNELS):
            try:
                # the headset refuses for a moment after the previous link closed
                t = _connect_with_retry(mac, channel, RETRYABLE_ERRNOS if i == 0 else FALLBACK_RETRYABLE_ERRNOS)
                break
            except BmapError as e:
                error = error or e
        else:
            raise NoHeadset(str(error))
        try:
            battery(t)  # the first request after opening often goes unanswered
            time.sleep(0.3)
            yield name, t, DeviceManager(t)
        finally:
            t.close()


def labels(hosts):
    """Names, with the end of the address added where two hosts share a name."""
    names = [h.name for h in hosts]
    return {h.mac: h.name if names.count(h.name) == 1 else "%s (%s)" % (h.name, h.mac[-5:]) for h in hosts}
