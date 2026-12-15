import "../style/Phenix/Style" as SharedStyle
import qs.services

SharedStyle.ControlGroup {
    spacingUnit: Config.spacing.xxs
    preferredGap: joinMode === "separate" ? Config.spacing.xs : spacingUnit / 2
    cornerOf: parent?.cornerContext ?? null
}
