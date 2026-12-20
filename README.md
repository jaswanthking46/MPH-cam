# MPH Cam

MPH Cam turns an Android phone into a Windows webcam over USB or Wi-Fi. It is a fork of [Plugcam](https://github.com/Qwinty/plugcam) with extra picture controls, a performance guard and per-phone settings. It works with Android 12 or newer phones of any brand.

## Download

Get the latest installer or portable ZIP from [GitHub Releases](https://github.com/jaswanthking46/MPH-cam/releases/latest).

| File | Use |
| --- | --- |
| `MPH.Cam_<version>_x64-setup.exe` | Installer. Installs MPH Cam and the "MPHcam Camera" device. |
| `MPH.Cam_<version>_x64-portable.zip` | Portable. Extract it and run `MPH Cam.exe`. Settings stay in the `data` folder next to it. |
| `*.sha256` | Checksums for the files above. |
| `latest.json` | Update manifest used by the in-app updater. |

GitHub shows the space in the file names as a dot. The files are not code-signed yet, so Windows SmartScreen may warn you: click *More info → Run anyway*. The installer needs administrator rights.

## Features

- **USB or Wi-Fi** capture over ADB, with no app on the phone. Wi-Fi pairing uses a QR code, a 6-digit code or the USB cable.
- **Any Android 12+ phone.** Each phone reports its lenses and frame rates. Lenses that give no picture are hidden for that model and can be shown again.
- **60 fps**, from a regular mode when the phone offers it, or from the phone's slow-motion (high-speed) mode. High-speed is capped at 1080p and turns off for a lens if it gives no picture or stays too slow.
- **Picture controls:** color sliders, filters (Natural, Vivid, Portrait, Night, Vintage, Mono, Warm, Cool, Dramatic, Cinematic), beauty, auto color grade, stabilization, cinematic 2.39:1 bars, rotation, mirror, flashlight, zoom and pan.
- **Performance guard:** pauses beauty, auto grade and then the window preview when frames take too long, and restores them when there is headroom.
- **Per-phone, per-lens profiles** for the picture settings, with automatic saving and switching.
- **Automatic updates** from this repository's GitHub Releases (see below).
- 13 languages, tray icon, start with Windows, diagnostics and a bug report file.

## Automatic updates

- MPH Cam checks `latest.json` from the latest GitHub Release shortly after start and once a day (turn it off in *Settings → Updates*).
- When a newer version is found, an *Update* button appears in the window and in *Settings → Updates*. Nothing installs until you click it. *Check now* runs a check at once.
- The update files are signed. MPH Cam refuses an update whose signature does not match the public key built into the app (`plugins.updater.pubkey` in `src-tauri/tauri.conf.json`).
- Installed copies download the installer and run it. Portable copies download the portable ZIP, replace their own files (keeping `data`) and start again.
- Versions before 0.3.1 had updates turned off, so install 0.3.1 or later once by hand first.

## Build from source

The app source is in [`MPHcam-source-colour-patch/`](MPHcam-source-colour-patch/). It needs Windows 10/11, Node.js 24+, pnpm, Rust stable and Visual Studio 2022 with the C++ workload.

```powershell
cd MPHcam-source-colour-patch
powershell -ExecutionPolicy Bypass -File .\BUILD-MPHCAM.ps1
```

The script builds without installing anything and writes the installer and portable ZIP to `src-tauri\target\release\bundle\`. See [`BUILD-INSTRUCTIONS-MPHCAM.txt`](MPHcam-source-colour-patch/BUILD-INSTRUCTIONS-MPHCAM.txt) for details.

### Signed release build

To publish an update, the build must be signed with the updater key:

1. Bump the version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`.
2. Add release notes as `docs/releases/v<version>.md`.
3. Set `TAURI_SIGNING_PRIVATE_KEY` to the text of the private key file (one line, for example with `$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content D:\MPHcam\.updater\mphcam.key -Raw).Trim()`) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, then run `BUILD-MPHCAM.ps1`. It builds the signed installer and ZIP, then runs `scripts/update-manifest.ps1` to write `latest.json`.
4. Create a GitHub Release with tag `v<version>` and attach the installer, the portable ZIP, their `.sha256` files and `latest.json`. The tag must match the version.

The private key is kept outside the repo (in `D:\MPHcam\.updater\` on this PC, ignored by git). The same values are stored as the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` for the `release` workflow. Keep the private key and password secret: anyone who has them can sign updates.

## Repository layout

- `MPHcam-source-colour-patch/` — app source (Tauri + Rust + Svelte), scripts, tests and release notes.
- `README.md`, `LICENSE.txt`, `THIRD_PARTY_NOTICES.md`, `MPH.ico`, `MPH-original.ico` — docs and icon sources.
- `Make-MPHcam-Icon.ps1`, `Apply-MPHcam-Icon.ps1`, `Allow-MPHcam-Firewall.ps1`, `Repair-MPHcam-WiFi.ps1`, `rcedit.exe` — helper scripts and tool.
- `MPH Cam.exe`, `resources/`, `licenses/`, `portable.txt`, `data/`, `icons-out/`, `.updater/`, `.freebuff/` — local portable app files and local data. These are not tracked by git.

## License

Apache-2.0. Based on Plugcam by Maxim Esipov (https://github.com/Qwinty/plugcam). See `LICENSE.txt` and `THIRD_PARTY_NOTICES.md`.
