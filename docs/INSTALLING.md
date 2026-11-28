# Installing AURIVO

AURIVO is distributed as a native desktop app. There is no browser component to
install separately and no account or cloud service is required.

## Windows

1. Download either the `.msi` or `.nsis.exe` installer for your architecture.
2. Run the installer. The NSIS build installs per user and does not require
   administrator rights.
3. Launch **AURIVO** from the Start menu. If Windows SmartScreen warns about an
   unsigned build, check the release checksum before choosing **More info → Run
   anyway**.

## macOS

1. Download the `.dmg` and open it.
2. Drag **AURIVO.app** into Applications.
3. On first launch, use **System Settings → Privacy & Security → Open Anyway**
   if Gatekeeper has not yet notarised the build.

## Linux

Install the `.deb` with `sudo apt install ./aurivo_<version>_amd64.deb`. The AppImage
build is self-contained: make it executable and run it directly. You need a
working PipeWire or ALSA setup for device enumeration.

## Verifying a download

Each release includes `SHA256SUMS.txt`. From the folder containing the download:

```bash
sha256sum -c SHA256SUMS.txt
```

On Windows PowerShell:

```powershell
Get-FileHash .\aurivo-installer.msi -Algorithm SHA256
```

Compare the printed hash with the entry for that file in the manifest.

## First-run checklist

- Select an input and output device, or leave both blank for system defaults.
- Press **Start** and speak; the level bar and spectrum should move.
- If nothing is heard, check *Mute* and the output gain before troubleshooting
  devices. See [Support](SUPPORT.md) for the diagnostics to attach to a report.
