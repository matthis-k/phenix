"""Produce equivalent manual and automatic previews for a structural comparison."""
import pathlib

base = pathlib.Path(__file__).parent
manual = (base / "ManualSpacing.qml").read_text()
auto = manual.replace("ColumnLayout {", "Style.SpaceColumn {")
auto = "\n".join(line for line in auto.splitlines() if not line.lstrip().startswith("spacing:")) + "\n"
(base / "AutomaticSpacing.qml").write_text(auto)
