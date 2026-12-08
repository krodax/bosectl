# bose tray

Linux tray icon and command line for a Bose headset: which hosts it is connected to (connect, disconnect,
"only this computer"), noise mode, sidetone, multipoint, equalizer, voice prompts and battery
(the level is the tray icon; a warning at 20 % and 10 %). A left click on the icon opens a settings window.
One native binary; the window is [Slint](https://slint.dev) drawn with Qt, so building needs Qt 6 and a C++ compiler.

    cd tray
    cargo install --path . --root ~/.local --locked     # installs ~/.local/bin/bose
    bose                      # hosts, battery, settings
    bose solo
    bose tray                 # tray icon (StatusNotifierItem, e.g. KDE Plasma)
    bose settings             # settings window

Needs BlueZ (`bluetoothctl`) and, for error messages from the tray, `notify-send`. The Rust version is pinned
in `rust-toolchain.toml`.

Tested on QuietComfort Ultra Headphones (0x4066, firmware 1.6.7). Pairings are never removed, and the computer
it runs on is never disconnected.
