import pytest

from pybmap.connection import BmapConnection
from pybmap.device_management import (DeviceManager, format_mac, parse_info,
                                      parse_list, parse_mac)
from pybmap.devices import DEVICES
from pybmap.errors import BmapDeviceError, BmapInvalidArgError, BmapTimeoutError

ME = bytes.fromhex("020000000001")
PHONE = bytes.fromhex("020000000002")


class FakeHeadset:
    def __init__(self):
        self.flags = {ME: 0x03, PHONE: 0x01}
        self.sent = []
        self.timeouts = 0
        self.obeys = True

    def send_recv(self, packet, drain=False):
        self.sent.append(packet)
        if self.timeouts:
            self.timeouts -= 1
            raise BmapTimeoutError("fake")
        block, func, op, n = packet[:4]
        body = packet[4:4 + n]
        if op == 1 and func == 4:
            p = b"\x03" + b"".join(self.flags)
        elif op == 1 and func == 5:
            p = body + bytes([self.flags[body], 2, 3]) + (b"laptop" if body == ME else b"phone")
        else:
            mac = body[-6:]
            if self.obeys:
                self.flags[mac] = 0x01 if func == 1 else 0x00
            return bytes([block, func, 7, 0])
        return bytes([block, func, 3, len(p)]) + p


def test_parsers():
    assert parse_list(b"\x03" + ME + PHONE) == [ME, PHONE]
    h = parse_info(PHONE + b"\x01\x02\x03phone")
    assert (h.name, h.connected, h.this_host) == ("phone", True, False)
    assert parse_list(b"") == []
    with pytest.raises(BmapDeviceError):
        parse_info(PHONE)


def test_mac_text():
    assert parse_mac("02:00:00:00:00:02") == PHONE
    assert parse_mac("020000000002") == PHONE
    assert format_mac(bytes.fromhex("02ab0000000c")) == "02:AB:00:00:00:0C"
    for bad in ("02:00:00:00:00", "02:00:00:00:00:02:03", "02:00:00:00:00:0g", "02 00 00 00 00 02", ""):
        with pytest.raises(BmapInvalidArgError):
            parse_mac(bad)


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
    with pytest.raises(BmapInvalidArgError):
        m.disconnect("02:00:00:00:00:01")
    m.solo()
    assert not any(p[1] == 3 for p in t.sent)


def test_reports_a_host_that_does_not_change():
    t = FakeHeadset()
    t.obeys = False
    m = DeviceManager(t, sleep=lambda _: None)
    assert not m.disconnect("02:00:00:00:00:02")
    done, failed = m.solo()
    assert not done and [h.name for h in failed] == ["phone"]


def test_retries_a_get_three_times():
    t = FakeHeadset()
    t.timeouts = 2
    assert len(DeviceManager(t).hosts()) == 2
    silent = FakeHeadset()
    silent.timeouts = 3
    with pytest.raises(BmapTimeoutError):
        DeviceManager(silent).hosts()
    assert len(silent.sent) == 3


def test_connection_exposes_its_transport():
    t = FakeHeadset()
    assert BmapConnection(t, DEVICES["qc_ultra2"]).transport is t
