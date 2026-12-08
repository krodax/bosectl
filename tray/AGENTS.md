# Agent notes for this fork

This file lives under `tray/` on the `tray` branch only, so it never ends up in a pull request to upstream.

## Repository layout

| Remote / branch | Holds | Pull request to upstream |
| --- | --- | --- |
| `upstream` = aaronsb/bosectl | the original; default branch `integration` | |
| `origin` = the fork | | |
| `integration` | untouched mirror, only for updates | |
| `feature/device-management` | host list/connect/disconnect (Python, Rust, C++) | possible |
| `feature/qc-ultra-gen1` | upstream PR #67 (0x4066, read only) plus sidetone, multipoint, mode writes | possible, after #67 |
| `feature/qc-ultra-gen1-eq-prompts` | equalizer and voice prompt writes, on top of the former | possible, its own pull request |
| `tray` (fork default) | merge of these plus `tray/` | never |

Rules:
- Library changes go on a `feature/*` branch started from `integration`, then merged into `tray`. Never commit
  library changes directly on `tray`, otherwise they cannot be offered upstream.
- Update from upstream: `git fetch upstream`, fast-forward `integration`, merge it into the feature branches and
  `tray`. If upstream merges PR #67, drop our copy in favour of theirs.
- Upstream wants every library change in Python, Rust and C++ with tests and a hardware report (`CONTRIBUTING.md`).
  The branches have the code and tests in all three; the hardware reports and pull request texts are not written.
  C++ has not run against hardware.
- The owner may submit after a test period (reminder 2026-12-22). Never open a pull request, issue or comment
  upstream without being asked.
- The fork is public: no device names, Bluetooth addresses or personal paths in commits.
- Commits use the GitHub noreply address set in this clone's git config.

## Build, test, install

    cd rust && cargo test
    cd tray && cargo test && cargo install --path . --root ~/.local --locked --force
    cd python && PYTHONPATH=. python -m pytest      # needs pytest in a venv; system python (uv builds lack Bluetooth)

Restart the tray after installing (`bose tray`; a second start exits at once). Do not use `pkill -f` with a pattern
that also occurs in your own shell command.

## Facts about the headset (QuietComfort Ultra, 0x4066, firmware 1.6.7)

- BMAP on RFCOMM channel 2. The first request after opening often goes unanswered; reconnecting right after a close
  is refused for a moment (the library retries).
- Writes verified by reading back: sidetone off/low/medium, mode quiet/aware/immersion, multipoint off/on,
  equalizer (bass), voice prompts off/on (the last byte of the [1.3] reply changed 01 to 00 and stayed; unknown).
  Not verified: sidetone high, equalizer mid/treble, name, noise-cancelling level.
- DeviceManagement block 4: [4.1] connect (payload 0x00 + address), [4.2] disconnect (address), [4.4] list,
  [4.5] info (flags 0x01 connected, 0x02 the asking computer). [4.3] removes a pairing: never send it.
- Turning multipoint off drops the other hosts; they do not come back on their own.
- Test writes only when the owner agrees, read the old value first and restore it.

## Ideas not done

- Hardware report and pull request texts for the three branches.
