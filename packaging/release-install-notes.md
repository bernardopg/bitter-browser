## Install

| System | Command |
| --- | --- |
| Any distribution | `curl -fsSL https://browser.bebitterbebetter.com.br/install.sh \| sh` (native package and automatic updates) |
| Arch Linux (AUR) | `yay -S bitter-browser` or `yay -S bitter-browser-bin` |
| Arch Linux, Arch Linux ARM (pacman) | The installer above adds the signed repository, or [add it by hand](https://github.com/bernardopg/bitter-browser/blob/main/docs/distribution.md#arch-linux-pacman-repository) |
| Debian 13, Ubuntu 26.04, Linux Mint 23 | `sudo apt install ./bitter-browser_@VERSION@-1_amd64.deb`, then updates come with `apt upgrade` |
| Fedora 44 | `sudo dnf install ./bitter-browser-@VERSION@-1.fc44.x86_64.rpm`, then updates come with `dnf upgrade` |
| openSUSE Tumbleweed | the installer above adds the signed repository, or [add it by hand](https://github.com/bernardopg/bitter-browser/blob/main/docs/distribution.md#opensuse-tumbleweed); updates come with `zypper dup` |
| Flatpak | `flatpak install --user https://browser.bebitterbebetter.com.br/packages/bitter-browser.flatpakref`, then updates come with `flatpak update` |
| Other (glibc 2.41+) | `tar -xJf bitter-browser-@VERSION@-linux-x86_64.tar.xz && ./bitter-browser-@VERSION@-linux-x86_64/install.sh` |

Check a download: `sha256sum -c bitter-browser-@VERSION@-sha256.txt --ignore-missing` and
`gh attestation verify <file> --repo bernardopg/bitter-browser`.
Every distribution and desktop: [docs/distribution.md](https://github.com/bernardopg/bitter-browser/blob/main/docs/distribution.md). What is supported: [docs/support.md](https://github.com/bernardopg/bitter-browser/blob/main/docs/support.md).
