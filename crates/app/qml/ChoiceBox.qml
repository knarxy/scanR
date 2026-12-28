import QtQuick
import QtQuick.Controls as QQC2

/// A combo box whose selection follows `value`, whatever happens to the list of choices.
QQC2.ComboBox {
    id: box

    property var value

    signal chosen(value: var)

    function sync() {
        currentIndex = indexOfValue(value);
    }

    textRole: "text"
    valueRole: "value"
    implicitContentWidthPolicy: QQC2.ComboBox.WidestText

    onValueChanged: sync()
    onModelChanged: Qt.callLater(sync)
    Component.onCompleted: sync()
    onActivated: chosen(currentValue)
}
