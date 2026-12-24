# GRUB appearance

Phenix provides a palette-aware GRUB theme when GRUB and Stylix are enabled.
The theme compiles unpatched Hack Regular into two PFF2 fonts, avoiding the
application-font-size coupling in Stylix's default GRUB target. It does not
change EFI graphics modes or desktop font settings.

```nix
phenix.de.theme.grub = {
  menuFontSize = 24;
  terminalFontSize = 22;
};
```

Set `phenix.de.theme.grub.enable = false;` to use the original Stylix target.
The larger default menu has a 76% screen width and 52-pixel rows. Adjust the
two font sizes for unusually small or high-DPI displays.

After rebuilding the bootloader, verify the menu at the firmware's native
resolution, open the command line with C, and use `lsfonts` to check the
Phenix Hack Regular 22 and 24 fonts. Check the generation submenu, automatic
timeout, keyboard selection and the normal encrypted boot path. Actual
firmware rendering must be tested on hardware.
