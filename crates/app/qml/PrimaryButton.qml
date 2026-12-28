import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

/// The main action of a window or dialog: a filled button, light on dark.
QQC2.Button {
    id: button

    property bool primary: true
    /// Used instead of the normal icon on the light background.
    property url darkIcon

    readonly property bool filled: primary && enabled

    background.visible: !filled
    Accessible.name: text

    Rectangle {
        anchors.fill: parent
        visible: button.filled
        radius: Kirigami.Units.cornerRadius
        color: button.down ? "#b8b8b8" : button.hovered ? "#ffffff" : "#e2e2e2"
        border.width: button.visualFocus ? 2 : 0
        border.color: Kirigami.Theme.focusColor

        Row {
            anchors.centerIn: parent
            spacing: Kirigami.Units.smallSpacing * 1.5
            Image {
                anchors.verticalCenter: parent.verticalCenter
                visible: button.darkIcon.toString() !== ""
                width: Kirigami.Units.iconSizes.smallMedium
                height: width
                source: button.darkIcon
                sourceSize: Qt.size(width * Screen.devicePixelRatio, height * Screen.devicePixelRatio)
            }
            QQC2.Label {
                anchors.verticalCenter: parent.verticalCenter
                text: button.text
                color: "#141414"
                font.weight: Font.DemiBold
            }
        }
    }
}
