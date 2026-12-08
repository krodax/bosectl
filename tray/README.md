# bose tray

Shows which hosts the Bose headset knows and connects or disconnects them (Linux).

    uv tool install --python /usr/bin/python3 ./tray     # from the repository root
    bose                      # list hosts and battery
    bose solo                 # only this computer
    bose disconnect NAME      # also: connect
    bose-tray                 # tray icon

Everything including Qt is installed into uv's own environment; the checkout is not needed afterwards.
It needs a system Python 3.11+ with Bluetooth sockets (uv's own Python builds have none) and BlueZ.
Update after a change: add `--reinstall` to the install command.

Uses `pybmap.device_management`, tested on QuietComfort Ultra Headphones (0x4066, firmware 1.6.7).
It can connect and disconnect, never remove a pairing, and never disconnects the computer it runs on.
