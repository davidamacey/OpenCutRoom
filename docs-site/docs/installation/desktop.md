# Desktop app

The desktop app is the same editor in one window. The server runs inside the app, reachable only from your own computer, so there is no login page. The editing engine, the assistant host and a headless browser for captions ship with it.

| System | Packages |
| --- | --- |
| Linux x86_64 | `.deb`, AppImage |
| Windows x64 | installer |
| macOS 13.5 or later | `.app`, dmg |

Download the newest Linux packages from release [0.2.1](https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.2.1); later releases ship the Docker image alone for now. They need glibc 2.39 or newer: Ubuntu 24.04, Debian 13 or later. They do not start on Ubuntu 22.04 or Debian 12.

For Windows and macOS there is no download so far, so you build your own. The steps, the tools each system needs, and signing are in `apps/desktop/README.md` in the repository.

## Checking a download

Each system's packages come with a list of their SHA-256 checksums, `SHA256SUMS-<os>-<arch>.txt`. Put the list beside the file you downloaded and run the line for your system.

Linux:

```sh
sha256sum -c --ignore-missing SHA256SUMS-linux-x86_64.txt
```

macOS, with `aarch64` for Apple Silicon and `x86_64` for Intel:

```sh
shasum -a 256 -c SHA256SUMS-macos-aarch64.txt
```

Windows, in PowerShell. Compare the hash it prints with the one in `SHA256SUMS-windows-x86_64.txt` (the letters' case differs):

```powershell
Get-FileHash .\OpenCutRoom_*-setup.exe -Algorithm SHA256
```

A match shows the download is whole and is the listed file. It does not show who made it.

## Signatures

The release notes say how a release's packages are signed. Unless they say otherwise:

- **Linux:** the packages are not signed. Check the checksum.
- **Windows:** the installer is not signed, so SmartScreen warns about it ("More info", "Run anyway"). Smart App Control on Windows 11 can block it.
- **macOS:** the app is not notarised, so macOS blocks a downloaded copy until you allow it under System Settings, Privacy & Security.

## Differences from the web app

- Claude Code is not bundled. Install it, and the app finds it on your `PATH`. It uses the same sign-in as your terminal, so signing out in the app signs out both. After an update from 0.1.1, sign in once more if you had only signed in inside the app.
- The file browser shows your video, picture, desktop and download folders, read-only. Choose **Edit media folders** in the menu to change the list, then restart.
- Finished films go to an `OpenCutRoom` folder in your videos folder.
- On Ubuntu 24.04 and later, install the `.deb` rather than the AppImage: captions and motion graphics need a sandbox permission that only the `.deb` installs.
- The assistant's shell and file tools cannot read the app's own files that hold keys and sign-ins. If the data folder's path holds `*`, `?`, `[`, `]` (or, outside Windows, `:` or `\`), the assistant refuses to start a request rather than leave them open.

Other computers' services, such as generation or transcription on a home server, are set up in **Settings** as in the web app.
