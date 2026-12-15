import qs.services
import "../style/Phenix/Style" as Style

Style.TooltipBubble {
    property var preferredAccent
    accent: preferredAccent ?? tones.text
    fallbackTones: Config.controlTones
    corner: Math.min(Config.styling.shapeRadius, 8)
    paddingX: Config.spacing.sm
    paddingY: Config.spacing.xs
    lineGap: Config.spacing.xxs
}
