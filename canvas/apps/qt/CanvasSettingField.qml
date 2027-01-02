import QtQuick
import Phenix.Style 1.0 as Style

// Canvas supplies its current palette; shared PlainTextField owns chrome,
// numeric sizing, suffix and pointer geometry.
Style.PlainTextField {
    id:field
    required property color surface
    required property color outline
    required property color focusOutline
    required property color muted
    required property color foreground
    compact:true
    selectByMouse:true
    theme:Style.ControlTheme {
        target:field
        tones:Style.Tones {
            card:field.surface
            text:field.foreground
            mutedText:field.muted
            groove:field.outline
            accent:field.focusOutline
            onAccent:field.surface
        }
    }
}
