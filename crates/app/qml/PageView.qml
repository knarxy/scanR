import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.scanr

/// Shows one page: the selected one, or the one that is just being scanned.
Rectangle {
    id: view

    /// The list entry of the selected page, or null.
    required property var page
    required property bool scanning
    required property real progress
    required property string emptyText
    required property string emptyHint

    /// Show the running scan instead of the selected page.
    property bool followScan: true
    property bool cropping: false
    /// Magnification, where 1 is the size on paper. 0 fits the page into the window.
    property real zoom: 0

    readonly property bool showsScan: (scanning && followScan) || settling
    readonly property bool hasPage: page !== null && !showsScan
    readonly property real effectiveZoom: zoom > 0 ? zoom : fitZoom

    /// The finished page is still being loaded, so the live preview stays a moment longer.
    property bool settling: false

    readonly property real pixelsPerInch: 96
    readonly property size paperSize: {
        if (!page) {
            return Qt.size(1, 1);
        }
        const width = page.imageWidth / page.dpi * pixelsPerInch;
        const height = page.imageHeight / page.dpi * pixelsPerInch;
        return page.sideways ? Qt.size(height, width) : Qt.size(width, height);
    }
    readonly property real margin: Kirigami.Units.largeSpacing * 2
    readonly property real fitZoom: Math.max(0.05, Math.min((width - 2 * margin) / paperSize.width, (flick.height - 2 * margin) / paperSize.height))

    signal cropRequested(x: real, y: real, width: real, height: real)

    function refresh() {
        live.refresh();
    }

    function settle() {
        settling = true;
    }

    function zoomBy(factor) {
        zoomTo(effectiveZoom * factor, width / 2, height / 2);
    }

    /// Changes the magnification while the point at x, y stays where it is.
    function zoomTo(value, x, y) {
        const before = effectiveZoom;
        const next = Math.max(0.1, Math.min(8, value));
        const px = (flick.contentX + x - sheet.x) / before;
        const py = (flick.contentY + y - sheet.y) / before;
        zoom = next;
        flick.contentX = Math.max(0, Math.min(flick.contentWidth - flick.width, px * next + sheet.x - x));
        flick.contentY = Math.max(0, Math.min(flick.contentHeight - flick.height, py * next + sheet.y - y));
    }

    color: Qt.darker(Kirigami.Theme.backgroundColor, 1.6)
    clip: true

    onPageChanged: {
        cropping = false;
        zoom = 0;
        if (!page) {
            settling = false;
        }
    }
    onCroppingChanged: {
        if (cropping) {
            selection.reset();
        }
    }

    Flickable {
        id: flick
        anchors.fill: parent
        anchors.bottomMargin: view.cropping ? cropBar.height : 0
        visible: view.hasPage
        contentWidth: Math.max(width, sheet.width + 2 * view.margin)
        contentHeight: Math.max(height, sheet.height + 2 * view.margin)
        boundsBehavior: Flickable.StopAtBounds
        interactive: !view.cropping && (contentWidth > width || contentHeight > height)
        QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
        QQC2.ScrollBar.horizontal: QQC2.ScrollBar {}

        WheelHandler {
            acceptedModifiers: Qt.ControlModifier
            onWheel: event => {
                const at = flick.contentItem.mapToItem(flick, event.x, event.y);
                view.zoomTo(view.effectiveZoom * Math.pow(1.2, event.angleDelta.y / 120), at.x, at.y);
            }
        }

        Rectangle {
            id: sheet
            x: Math.round((flick.contentWidth - width) / 2)
            y: Math.round((flick.contentHeight - height) / 2)
            width: Math.round(view.paperSize.width * view.effectiveZoom)
            height: Math.round(view.paperSize.height * view.effectiveZoom)
            color: picture.status === Image.Ready ? "transparent" : "#f4f4f4"

            Image {
                id: picture
                /// The page the visible pixels belong to.
                property url shown
                readonly property bool sideways: view.page?.sideways ?? false

                anchors.centerIn: parent
                width: sideways ? parent.height : parent.width
                height: sideways ? parent.width : parent.height
                rotation: view.page?.turn ?? 0
                source: view.page?.source ?? ""
                asynchronous: true
                cache: false
                retainWhileLoading: shown === source
                onStatusChanged: {
                    if (status === Image.Ready) {
                        shown = source;
                    }
                    if (status === Image.Ready || status === Image.Error) {
                        view.settling = false;
                    }
                }

                // Only as many pixels are read as the screen can show. While the window or the magnification
                // is changing, the picture is stretched and read again once things have settled.
                readonly property int wanted: Math.min(view.page?.imageWidth ?? 0, 4000, Math.ceil(width * Screen.devicePixelRatio))
                onWantedChanged: sourceSize.width === 0 || shown !== source ? sourceSize.width = wanted : sharpen.restart()
                Timer {
                    id: sharpen
                    interval: 200
                    onTriggered: picture.sourceSize.width = picture.wanted
                }
            }

            CropSelection {
                id: selection
                anchors.fill: parent
                visible: view.cropping
            }
        }
    }

    Item {
        anchors { fill: parent; margins: view.margin }
        visible: view.showsScan

        Rectangle {
            id: running
            anchors.centerIn: parent
            width: Math.min(parent.width, parent.height * live.ratio)
            height: live.ratio > 0 ? width / live.ratio : 0
            visible: live.ratio > 0
            color: Kirigami.Theme.backgroundColor

            LivePreview {
                id: live
                anchors.fill: parent
            }
            Rectangle {
                visible: view.progress > 0 && view.progress < 1
                width: parent.width
                height: 2
                y: parent.height * view.progress
                color: Kirigami.Theme.textColor
                opacity: 0.7
            }
        }
        ColumnLayout {
            anchors.centerIn: parent
            visible: view.scanning && view.progress === 0
            spacing: Kirigami.Units.largeSpacing
            QQC2.BusyIndicator {
                Layout.alignment: Qt.AlignHCenter
                running: visible
            }
            QQC2.Label { text: qsTr("The scanner is getting ready…") }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - view.margin * 4
        visible: !view.page && !view.showsScan && view.emptyText !== ""
        text: view.emptyText
        explanation: view.emptyHint
    }

    QQC2.ToolBar {
        id: cropBar
        visible: view.cropping
        position: QQC2.ToolBar.Footer
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        contentItem: RowLayout {
            spacing: Kirigami.Units.smallSpacing
            QQC2.Label {
                Layout.fillWidth: true
                Layout.leftMargin: Kirigami.Units.smallSpacing
                elide: Text.ElideRight
                text: qsTr("Drag the frame to the part of the page you want to keep.")
            }
            QQC2.Button {
                text: qsTr("Cancel")
                icon.source: "qrc:/scanr/icons/dialog-cancel.svg"
                onClicked: view.cropping = false
            }
            PrimaryButton {
                text: qsTr("Crop page")
                icon.source: "qrc:/scanr/icons/dialog-ok-apply.svg"
                darkIcon: "qrc:/scanr/icons/dialog-ok-apply-dark.svg"
                enabled: selection.changed
                onClicked: {
                    view.cropRequested(selection.startX, selection.startY, selection.endX - selection.startX, selection.endY - selection.startY);
                    view.cropping = false;
                }
            }
        }
    }
}
