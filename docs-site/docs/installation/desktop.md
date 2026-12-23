# Desktop app

The desktop app is the same editor in one window. The server runs inside the app, reachable only from your own computer, so there is no login page. The editing engine, the assistant host and a headless browser for captions ship with it.

| System | Packages |
| --- | --- |
| Linux x86_64 | `.deb`, AppImage |
| Windows x64 | installer |
| macOS 13.5 or later | `.app`, dmg |

No packages are published yet, so you build your own. The steps, the tools each system needs, and signing are in `apps/desktop/README.md` in the repository.

## Differences from the web app

- Claude Code is not bundled. Install it, and the app finds it on your `PATH`.
- The file browser shows your video, picture, desktop and download folders, read-only. Choose **Edit media folders** in the menu to change the list, then restart.
- Finished films go to an `OpenCutRoom` folder in your videos folder.
- On Ubuntu 24.04 and later, install the `.deb` rather than the AppImage: captions and motion graphics need a sandbox permission that only the `.deb` installs.

Other computers' services, such as generation or transcription on a home server, are set up in **Settings** as in the web app.
