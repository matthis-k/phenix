# Canvas app icon

`canvas-brush.png` is the transparent export of the bundled-tail ice Phenix
drawn in Phenix Canvas. To refresh packaged images, replace that export and run
`python apps/qt/branding/render-icons.py` with Pillow installed. Commit the
generated assets; packaging does not need Pillow.

The launcher applies the Android adaptive mask. The brand stays inside the
66 dp safe circle and the Android background is painted separately. The same
resources are packaged by both Android frontends.
