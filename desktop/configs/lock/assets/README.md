The opaque lock mode uses the packaged Rising Phenix artwork from
`configs/phenix-shell/assets/frontal-phenix-wallpaper.svg`.

The opt-in blur mode does not ship a wallpaper placeholder. Its helper takes
a disposable, low-resolution pre-lock screen image through a pipe, reduces
it again and blurs it. The locker only displays the processed derivative or an
opaque solid fallback. The VM's synthetic desktop artwork is in `tests/`.
