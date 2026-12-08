# bose tray

Linux tray icon and command line for a Bose headset: which hosts it is connected to (connect, disconnect,
"only this computer"), noise mode, sidetone, multipoint and battery
(the level is the tray icon; a warning at 20 % and 10 %). One native binary, no Qt or GTK.

    cd tray
    cargo install --path . --root ~/.local --locked     # installs ~/.local/bin/bose
    bose                      # hosts, battery, settings
    bose solo
    bose tray                 # tray icon (StatusNotifierItem, e.g. KDE Plasma)

Needs BlueZ (`bluetoothctl`) and, for error messages from the tray, `notify-send`. The Rust version is pinned
in `rust-toolchain.toml`.

Tested on QuietComfort Ultra Headphones (0x4066, firmware 1.6.7). Pairings are never removed, and the computer
it runs on is never disconnected.
