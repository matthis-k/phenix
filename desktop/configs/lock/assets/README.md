The default lock wallpaper is a preblurred derivative of the public
`configs/phenix-shell/assets/frontal-phenix-wallpaper.svg` (Rising). It contains
no screen pixels and is already blurred and downsampled before the lock loads it.

To regenerate from the repository root:

```sh
inkscape configs/phenix-shell/assets/frontal-phenix-wallpaper.svg \
  --export-width=480 --export-filename=/tmp/phenix-rising.png
python - <<'PY'
from PIL import Image, ImageFilter

source = Image.open("/tmp/phenix-rising.png").convert("RGB")
source.filter(ImageFilter.GaussianBlur(12)).resize(
    (160, 90), Image.Resampling.LANCZOS
).save("configs/lock/assets/rising-phenix-blurred.jpg", quality=82, optimize=True)
PY
```

The optional unblurred wallpaper is the original SVG and is copied into the
packaged locker as `assets/rising-phenix.svg`.
