import QtQuick
import qs.services

Text {
    id: root

    enum Role { Body, Heading, Caption, Supporting, Display, Action }
    property int role: SemanticLabel.Body

    font.pixelSize: {
        switch (role) {
        case SemanticLabel.Display: return 22;
        case SemanticLabel.Heading: return 15;
        case SemanticLabel.Caption: return 11;
        case SemanticLabel.Action: return 12;
        default: return 13;
        }
    }
    font.bold: role === SemanticLabel.Heading || role === SemanticLabel.Display
        || role === SemanticLabel.Action
    color: {
        switch (role) {
        case SemanticLabel.Caption: return Config.styling.text2;
        case SemanticLabel.Supporting: return Config.styling.text1;
        default: return Config.controlTones.text;
        }
    }
}
