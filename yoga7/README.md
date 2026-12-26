# macOS 27 on the Lenovo Yoga 7 2-in-1 14AKP10

A modified copy of [Stambha](https://github.com/garvitsurana271/stambha) v0.6.7, changed in December 2026
for one laptop: Ryzen AI 7 350, Radeon 860M, Realtek RTL8922AE Wi-Fi 7. Not affiliated with Stambha or Apple.

**Experimental. Back up first.** "Erase and Install" permanently wipes the partition you choose.

| Change | State |
|---|---|
| RTL8922AE Wi-Fi (2.4/5 GHz, 20 MHz only) | Joined a network on the real laptop, in the dry run |
| Dry run that also tests Wi-Fi | Works on the real laptop |
| Monitor scaling, ALC287 sound, power balance, touchscreen, pen, microSD (read-only) | Simulated tests only |
| Bluetooth calls (`--bluetooth-calls`), camera (`--camera`), microphones (`--microphone`) | Simulated tests only, off by default |

macOS 27 itself has not been installed on this laptop yet.

- `patches/`: the later changes as separate patches. They are already applied, except `airdrop-advertise.NOT-MERGED.patch`. The Wi-Fi port is in `crates/stela-driver-net/src/wifi/realtek/be/`.
- `scripts/`: the build scripts used. They are specific to one computer; set `YOGA_HOME` to your own folder.

## Not included

- macOS: get it from Apple.
- Realtek firmware `rtw8922a_fw-4.bin` and `rtl8922au_fw.bin`: get them from linux-firmware and put them in `crates/stela-loader/src/host_firmware/builtin/`. The build needs them.
- The submodules under `third_party/` (Linux, Mesa, LLVM, libdrm, xnu): see the original project.
- The original project's automated GitHub workflows.

Licensed as the original: GPL-2.0, see `LICENSE`, `LICENSES/`, `NOTICE` and `DISCLAIMER`.
