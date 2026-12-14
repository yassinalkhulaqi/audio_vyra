# Platform support

What is supported, what has been verified, and what is best-effort. "Verified"
means an artifact was actually built and, where possible, launched on that
platform - never an assumption.

## Support matrix

| Platform | Architecture | Status | Installers | Verified |
|----------|--------------|--------|------------|----------|
| Windows 10/11 | x86_64 | Supported | NSIS `.exe`, MSI `.msi` | Not on this host - built by the release workflow |
| Linux (Ubuntu 22.04+, Debian 12+, Fedora 38+) | x86_64 | Supported | `.deb`, `.rpm`, `.AppImage` | Yes - all three built at 0.1.0; `.deb` installed, launched and removed; AppImage launched |
| macOS 10.15+ | Apple Silicon (arm64) | Supported | `.dmg`, `.app` | Not on this host - built by the release workflow |
| macOS 10.15+ | Intel (x86_64) | Supported | `.dmg`, `.app` | Not on this host - built by the release workflow |

32-bit targets, Windows ARM, macOS 10.14 and older, and mobile platforms are
not supported.

## Audio backends

| Platform | Backend | Notes |
|----------|---------|-------|
| Windows | WASAPI | Default device format must be F32 |
| macOS | CoreAudio | Microphone permission is required |
| Linux | ALSA / PipeWire | A working ALSA or PipeWire setup is required for device enumeration |

## Verified limitations

- Physical microphone/speaker testing is manual and hardware-dependent; the
  automated suite uses synthetic audio. See `docs/TESTING.md` for the manual
  checklist.
- Windows and macOS installers are produced by GitHub Actions. They have not
  been validated from the Linux development host.
- Windows and macOS builds are **unsigned** unless signing secrets are
  configured; SmartScreen / Gatekeeper warnings are expected until then.

## Signing and notarisation

| Platform | Requirement | Status |
|----------|-------------|--------|
| Windows | Authenticode certificate for a trusted `.exe`/`.msi` | Not configured |
| macOS | Developer ID certificate + notarisation | Not configured |
| Linux | None (optional GPG signing for packages) | Not configured |

Configure the secrets listed in `docs/RELEASING.md` to enable signing. Never
claim a build is signed unless the certificate was actually applied.
