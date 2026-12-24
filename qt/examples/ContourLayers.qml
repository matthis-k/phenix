import QtQuick
import Phenix.Style as Style

Style.Surface {
    id: outer
    fillRole: "window"
    readonly property var layers: [one, two, three, four, five]
    Item {
        anchors.fill: parent
        Style.Surface {
            id: one
            anchors.fill: parent
            inset: 4
            color: tones.groove
            Item {
                anchors.fill: parent
                Style.Surface {
                    id: two
                    anchors.fill: parent
                    inset: 4
                    color: tones.control
                    Item {
                        anchors.fill: parent
                        Style.Surface {
                            id: three
                            anchors.fill: parent
                            inset: 4
                            color: tones.groove
                            Item {
                                anchors.fill: parent
                                Style.Surface {
                                    id: four
                                    anchors.fill: parent
                                    inset: 4
                                    color: tones.control
                                    Item {
                                        anchors.fill: parent
                                        Style.Surface {
                                            id: five
                                            anchors.fill: parent
                                            inset: 4
                                            color: tones.groove
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
