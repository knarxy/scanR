import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.scanr

QQC2.ToolBar {
    id: bar

    required property ScannerBackend scanner
    required property PageModel pages
    required property PageView view
    required property var page
    required property int number
    required property string deviceLabel
    required property list<QQC2.Action> zoomActions

    readonly property string activity: {
        if (scanner.stopping) {
            return qsTr("Cancelling…");
        }
        if (scanner.scanning) {
            return scanner.progress > 0 ? qsTr("Scanning page %1… %2 %").arg(pages.count + 1).arg(Math.round(scanner.progress * 100)) : qsTr("The scanner is getting ready…");
        }
        if (pages.exporting) {
            return pages.exported < pages.exportTotal ? qsTr("Saving page %1 of %2…").arg(pages.exported + 1).arg(pages.exportTotal) : qsTr("Saving…");
        }
        if (scanner.searching) {
            return qsTr("Looking for scanners…");
        }
        if (scanner.connecting) {
            return qsTr("Connecting to the scanner…");
        }
        return scanner.ready ? (deviceLabel || scanner.device) : qsTr("No scanner connected");
    }

    position: QQC2.ToolBar.Footer
    padding: 0
    implicitHeight: Kirigami.Units.gridUnit * 1.9
    leftPadding: Kirigami.Units.largeSpacing

    contentItem: RowLayout {
        spacing: Kirigami.Units.largeSpacing

        QQC2.Label {
            text: bar.activity
            elide: Text.ElideRight
            Layout.maximumWidth: Kirigami.Units.gridUnit * 20
        }
        QQC2.ProgressBar {
            id: progressBar
            Accessible.name: bar.activity
            implicitHeight: 4
            background: null
            contentItem: Rectangle {
                radius: 2
                color: "#3c3c3c"
                Rectangle {
                    width: parent.width * progressBar.position
                    height: parent.height
                    radius: 2
                    color: "#d0d0d0"
                }
            }
            padding: 0
            visible: bar.scanner.scanning || bar.pages.exporting
            Layout.preferredWidth: Kirigami.Units.gridUnit * 12
            value: bar.scanner.scanning ? bar.scanner.progress : bar.pages.exportTotal > 0 ? bar.pages.exported / bar.pages.exportTotal : 0
        }
        QQC2.ToolButton {
            visible: bar.pages.exporting
            text: qsTr("Cancel")
            onClicked: bar.pages.stopExport()
        }
        Item { Layout.fillWidth: true }
        QQC2.Label {
            visible: bar.view.hasPage
            text: qsTr("Page %1 of %2").arg(bar.number).arg(bar.pages.count)
        }
        QQC2.Label {
            visible: bar.view.hasPage
            color: Kirigami.Theme.disabledTextColor
            text: {
                if (!bar.page) {
                    return "";
                }
                const width = Math.round(bar.page.imageWidth / bar.page.dpi * 25.4);
                const height = Math.round(bar.page.imageHeight / bar.page.dpi * 25.4);
                return bar.page.sideways ? qsTr("%1 × %2 mm").arg(height).arg(width) : qsTr("%1 × %2 mm").arg(width).arg(height);
            }
        }
        RowLayout {
            visible: bar.view.hasPage
            spacing: 0
            ToolBarButton { action: bar.zoomActions[0] }
            QQC2.Label {
                horizontalAlignment: Text.AlignHCenter
                Layout.preferredWidth: Kirigami.Units.gridUnit * 2.5
                text: qsTr("%1 %").arg(Math.round(bar.view.effectiveZoom * 100))
            }
            ToolBarButton { action: bar.zoomActions[2] }
            ToolBarButton { action: bar.zoomActions[1] }
        }
    }
}
