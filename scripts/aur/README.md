# AUR-Pakete (Arch, CachyOS)

Zwei Pakete, beide werden vom Release-Workflow (`.github/workflows/release.yml`, Job `aur`) bei jedem Tag `v*` aktualisiert:

- `tiu-audio-player`: baut aus dem Quellcode des Tags (`cargo`).
- `tiu-audio-player-bin`: nimmt das fertige `TIU-Audio-Player-linux-x86_64.tar.gz` vom Release.

Der Job setzt `pkgver` (aus dem Tag) und berechnet die Prüfsummen mit `updpkgsums`; die `PKGBUILD`s hier tragen nur Platzhalter (`SKIP`).

## Einmalig einrichten

1. Konto auf <https://aur.archlinux.org> anlegen.
2. SSH-Schlüssel nur für das AUR erzeugen: `ssh-keygen -t ed25519 -f aur_key -C aur`. Den öffentlichen Teil (`aur_key.pub`) im AUR unter *My Account > SSH Public Key* eintragen.
3. Den privaten Teil (Inhalt von `aur_key`) in GitHub als Secret `AUR_SSH_PRIVATE_KEY` speichern (Repository > Settings > Secrets and variables > Actions).
4. Release wie gewohnt auslösen (Tag `v*` setzen oder *Run workflow*). Die ersten Pushes legen die beiden Pakete im AUR an.

Ohne das Secret wird der Job übersprungen.

## Von Hand prüfen (auf Arch/CachyOS)

```bash
cd scripts/aur/tiu-audio-player-bin   # oder tiu-audio-player
updpkgsums && makepkg -si
```

Danach `namcap PKGBUILD` und `namcap *.pkg.tar.zst` laufen lassen.
