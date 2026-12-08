import pytest

from pybmap.device_management import DeviceManager, parse_info, parse_list
from pybmap.errors import BmapError

ME = bytes.fromhex("020000000001")
PHONE = bytes.fromhex("020000000002")


class FakeHeadset:
    def __init__(self):
        self.flags = {ME: 0x03, PHONE: 0x01}
        self.sent = []

    def send_recv(self, packet, drain=False):
        self.sent.append(packet)
        block, func, op, n = packet[:4]
        body = packet[4:4 + n]
        if op == 1 and func == 4:
            p = b"\x03" + b"".join(self.flags)
        elif op == 1 and func == 5:
            p = body + bytes([self.flags[body], 2, 3]) + (b"laptop" if body == ME else b"phone")
        else:
            mac = body[-6:]
            self.flags[mac] = 0x01 if func == 1 else 0x00
            return bytes([block, func, 7, 0])
        return bytes([block, func, 3, len(p)]) + p


def test_parsers():
    assert parse_list(b"\x03" + ME + PHONE) == [ME, PHONE]
    h = parse_info(PHONE + b"\x01\x02\x03phone")
    assert (h.name, h.connected, h.this_host) == ("phone", True, False)


def test_solo_disconnects_only_others_and_connect_restores():
    t = FakeHeadset()
    m = DeviceManager(t, sleep=lambda _: None)
    done, failed = m.solo()
    assert [h.name for h in done] == ["phone"] and not failed
    assert bytes([4, 2, 5, 6]) + PHONE in t.sent
    assert m.connect("02:00:00:00:00:02")
    assert bytes([4, 1, 5, 7, 0]) + PHONE in t.sent


def test_never_disconnects_this_computer_or_removes_a_pairing():
    t = FakeHeadset()
    m = DeviceManager(t, sleep=lambda _: None)
    with pytest.raises(BmapError):
        m.disconnect("02:00:00:00:00:01")
    m.solo()
    assert not any(p[1] == 3 for p in t.sent)
