import qs.services
import "../style/Phenix/Style" as Style

Style.ValueSlider {
    readonly property bool localPalette: tones !== Config.controlTones
    tones: paletteSurface?.tones ?? Config.controlTones
    hitHeight: Config.controlMetrics.hitHeight
    bodyHeight: Config.controlMetrics.sliderBodyHeight
    naturalLength: Config.controlMetrics.sliderNaturalLength
    maximumLength: Config.controlMetrics.sliderMaximumLength
    accentColor: localPalette ? tones.accent : Config.colors.blue
    focusColor: localPalette ? tones.accent : Config.styling.primaryAccent
    mutedIndicator: localPalette ? tones.mutedText : Config.styling.text2
    indicatorThickness: Config.controlMetrics.markerWidth
    trackGap: Config.controlMetrics.trackGap
    outerRadius: Config.controlMetrics.outerRadius
    innerRadius: Config.controlMetrics.innerRadius
    indicatorRadius: Config.controlMetrics.markerRadius
    padding: Config.controlMetrics.padding
}
