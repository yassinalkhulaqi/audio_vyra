# Installing AURIVO

AURIVO is a native desktop app: download the installer for your platform from
the [Releases](https://github.com/yassinalkhulaqi/audio_vyra/releases) page,
install it and launch it. No Rust, Cargo, Node.js or developer environment is
required.

> The first official release has not been published yet. Until it is, build from
> source with [`docs/BUILDING.md`](BUILDING.md). The instructions below describe
> the release artifacts produced by `.github/workflows/release.yml`.

## System requirements

| Platform | Supported versions | Architecture |
|----------|--------------------|--------------|
| Windows | Windows 10 / 11 | x86_64 |
| macOS | macOS 10.15 (Catalina) or newer | Apple Silicon (arm64) and Intel (x86_64) |
| Linux | Ubuntu 22.04+, Debian 12+, Fedora 38+ and compatible distributions | x86_64 |

A working microphone and output device are needed for live processing. Driver
stack: WASAPI (Windows), CoreAudio (macOS), ALSA or PipeWire (Linux).

## Windows

1. Download `AURIVO_<version>_x64-setup.exe` (NSIS) or
   `AURIVO_<version>_x64_en-US.msi`.
2. Run the installer. The NSIS build installs per user and does not need
   administrator rights; the MSI can be installed machine-wide by an
   administrator.
3. Launch **AURIVO** from the Start menu (or the desktop shortcut).
4. The WebView2 runtime is required. It ships with Windows 11 and current
   Windows 10; the NSIS installer offers to download it if it is missing.

If Windows SmartScreen warns about an unsigned build, verify the SHA-256
checksum first (see below), then choose **More info → Run anyway**.

## macOS

1. Download `AURIVO_<version>_aarch64.dmg` (Apple Silicon) or
   `AURIVO_<version>_x64.dmg` (Intel).
2. Open the DMG and drag **AURIVO.app** into **Applications**.
3. Launch it from Launchpad or Applications.

Unsigned builds are blocked by Gatekeeper: open **System Settings → Privacy &
Security** and choose **Open Anyway**. Signed and notarised builds have no such
step. Microphone access must be granted on first use (**Privacy & Security →
Microphone**).

## Linux

### Debian / Ubuntu (.deb)

```bash
sudo apt install ./AURIVO_<version>_amd64.deb
aurivo-desktop
```

`apt` pulls in the WebKitGTK and GTK runtime dependencies automatically.

### Fedora / RHEL / openSUSE (.rpm)

```bash
sudo rpm -i AURIVO-<version>-1.x86_64.rpm
# or: sudo dnf install ./AURIVO-<version>-1.x86_64.rpm
aurivo-desktop
```

### AppImage (any distribution)

```bash
chmod +x AURIVO_<version>_amd64.AppImage
./AURIVO_<version>_amd64.AppImage
```

The AppImage bundles its dependencies and needs no installation. If FUSE is
unavailable, run it with `--appimage-extract-and-run`.

## Verifying a download

Every release includes `SHA256SUMS.txt`. From the folder containing the
downloads:

```bash
sha256sum -c SHA256SUMS.txt
```

On Windows PowerShell:

```powershell
Get-FileHash .\AURIVO_0.1.0_x64-setup.exe -Algorithm SHA256
```

Compare the printed hash with the entry for that file in the manifest.

## First-run checklist

- Select an input and output device, or leave both lists empty for the system
  defaults.
- Press **Start** and speak; the level bar and spectrum should move.
- If nothing is heard, check **Mute** and the output gain before
  troubleshooting devices.
- Presets and configuration live in the platform config directory
  (`~/.config/com.aurivo.desktop` on Linux) and can be backed up there.

## Uninstalling

- **Windows**: Settings → Apps → AURIVO → Uninstall.
- **macOS**: move AURIVO.app to the Trash.
- **Linux**: `sudo apt remove aurivo` (deb), `sudo rpm -e aurivo` (rpm) or
  delete the AppImage.

Presets and configuration in the platform config directory are kept; delete
them manually for a clean uninstall.

## Troubleshooting

| Problem | Fix |
|---------|-----|
| `Stream` error when starting | The device's default format is not F32; choose another device |
| No sound | Check **Mute**, output gain and the OS output device |
| Crackles or dropouts | Close CPU-heavy apps; watch overruns/underruns in **Audio health** |
| Linux: `error while loading shared libraries` | Install WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`) |
| macOS: app is damaged / cannot be opened | Unsigned build: use **Open Anyway**; verify the checksum |

More answers in [`docs/FAQ.md`](FAQ.md); report problems via
[`docs/SUPPORT.md`](SUPPORT.md).
