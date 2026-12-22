# MPH Cam

MPH Cam is a rebranded fork of Plugcam, an open-source Windows application that uses an Android phone as a webcam over USB or Wi-Fi.

## Current status

Version **0.3.0**. The Windows app is built and passes its tests. It works with Android 12 or newer phones of any brand over USB or Wi-Fi. There is no phone-model specific setup: each phone reports its own lenses and frame rates, lenses that give no picture are hidden for that model (and can be shown again), and high-speed 60 fps falls back to the regular mode when a lens cannot run it.

Release installers and the portable ZIP are on the GitHub Releases page, not in the source tree.

## Features added in 0.3.0

- Performance guard that pauses beauty, auto color grade and the window preview when a frame is slow, and restores them when there is headroom.
- *Cinematic* filter, 2.39:1 *Cinematic bars*, and a stronger *Auto color grade*.
- Per-phone, per-lens and per-connection (USB/Wi-Fi) profiles for the picture settings.
- 60 fps through slow-motion mode, capped at 1080p, with automatic fallback to regular mode when a lens cannot run it.
- Faster phone and lens switching: lens lists are loaded in the background and the last picture is held while a new stream starts.

## Branding

- Desktop application, executable and window title: MPH Cam (`MPH Cam.exe`)
- Windows DirectShow camera display name: `MPHcam Camera` (kept unchanged for compatibility)
- Windows application identifier: `com.mphcam.webcam` (unchanged, so existing settings are kept)
- Settings folder: `%APPDATA%\com.mphcam.webcam`
- Installer and portable package names: `MPH_Cam_<version>_x64-setup.exe`, `MPH_Cam_<version>_x64-portable.zip`
- Automatic updates: MPH Cam checks the latest GitHub Release (signed with its own key) at start and once a day, and installs the new version when you click *Update*. Installed copies run the new installer; portable copies swap their own files.

## Important notes

- The virtual-camera DLL keeps the internal filename `plugcam_cam.dll` for compatibility with the existing build scripts. Its registered camera display name is MPHcam Camera.
- Original source attribution, Apache-2.0 licence, and third-party notices are retained.
- This is an independent rebrand/fork and is not an official Plugcam release.

## Build

See `BUILD-INSTRUCTIONS-MPHCAM.txt` or run `powershell -ExecutionPolicy Bypass -File .\BUILD-MPHCAM.ps1`. Built files go to `src-tauri\target\release\bundle\`.

## Upstream project

Original project: https://github.com/Qwinty/plugcam
