# MPH Cam

MPH Cam is a rebranded fork of Plugcam, an open-source Windows application that uses an Android phone as a webcam over USB or Wi-Fi.

## Current status

This source package contains the MPH Cam branding changes. It has **not yet been built or tested as a Windows application**. Do not install or register the virtual camera until a build has been completed and tested.

## Branding changes

- Desktop application, executable and window title: MPH Cam (`MPH Cam.exe`)
- Windows DirectShow camera display name: `MPHcam Camera` (kept unchanged for compatibility)
- Windows application identifier: `com.mphcam.webcam` (unchanged, so existing settings are kept)
- Settings folder: `%APPDATA%\com.mphcam.webcam`
- Installer and portable package names: `MPH Cam_<version>_x64-setup.exe`, `MPH Cam_<version>_x64-portable.zip`
- Automatic update integration is disabled until MPH Cam has its own signed release channel. This prevents the fork from installing Plugcam updates.

## Important notes

- The virtual-camera DLL retains the internal filename `plugcam_cam.dll` for compatibility with the existing build scripts and source project. Its registered camera display name is MPHcam Camera.
- Original source attribution, Apache-2.0 licence, and third-party notices are retained.
- This is an independent rebrand/fork and is not an official Plugcam release.
- No installer or executable in this archive has been built or tested yet.

## Upstream project

Original project: https://github.com/Qwinty/plugcam
