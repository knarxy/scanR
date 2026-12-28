import QtCore
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.scanr

/// The less common scan settings, shown below their button in the tool bar.
QQC2.Popup {
    id: popup

    required property ScannerBackend scanner
    required property Settings store
    required property string source

    signal deviceChosen(name: string)

    readonly property var devices: {
        const found = scanner.deviceNames.map((name, i) => ({ value: name, text: scanner.deviceLabels[i] }));
        // A remembered scanner is used without searching, so it may not be in the list yet.
        if (scanner.device && !scanner.deviceNames.includes(scanner.device)) {
            found.unshift({ value: scanner.device, text: store.deviceLabel || scanner.device });
        }
        return found;
    }

    focus: true
    // A click on the button that opened it is left to the button, which closes it too.
    closePolicy: QQC2.Popup.CloseOnEscape | QQC2.Popup.CloseOnPressOutsideParent
    padding: Kirigami.Units.largeSpacing * 2
    width: Kirigami.Units.gridUnit * 19

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing
            QQC2.Label { text: qsTr("Scanner") }
            RowLayout {
                ChoiceBox {
                    Accessible.name: qsTr("Scanner")
                    Layout.fillWidth: true
                    implicitContentWidthPolicy: QQC2.ComboBox.ContentItemImplicitWidth
                    enabled: popup.devices.length > 0 && !popup.scanner.searching
                    model: popup.devices
                    value: popup.scanner.device
                    onChosen: value => popup.deviceChosen(value)
                }
                ToolBarButton {
                    text: qsTr("Search for scanners")
                    icon.source: "qrc:/scanr/icons/view-refresh.svg"
                    enabled: !popup.scanner.searching
                    onClicked: popup.scanner.search()
                }
            }
        }

        ColumnLayout {
            visible: popup.scanner.sources.length > 1
            spacing: Kirigami.Units.smallSpacing
            QQC2.Label { text: qsTr("Paper source") }
            ChoiceBox {
                Accessible.name: qsTr("Paper source")
                Layout.fillWidth: true
                model: popup.scanner.sources.map((name, i) => {
                    const kind = popup.scanner.sourceKinds[i];
                    return { value: name, text: kind === "feeder" ? qsTr("Document feeder") : kind === "duplex" ? qsTr("Document feeder, both sides") : qsTr("Flatbed") };
                })
                value: popup.source
                onChosen: value => popup.store.source = value
            }
        }

        Adjustment {
            text: qsTr("Brightness")
            value: popup.store.brightness
            onMoved: value => popup.store.brightness = value
        }
        Adjustment {
            text: qsTr("Contrast")
            value: popup.store.contrast
            onMoved: value => popup.store.contrast = value
        }
        QQC2.Button {
            Layout.alignment: Qt.AlignRight
            text: qsTr("Reset")
            enabled: popup.store.brightness !== 0 || popup.store.contrast !== 0
            onClicked: {
                popup.store.brightness = 0;
                popup.store.contrast = 0;
            }
        }
    }
}
