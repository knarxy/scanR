pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.scanr

/// The pages of the document as small pictures. They can be sorted by dragging or with Ctrl+Up and Ctrl+Down.
Rectangle {
    id: sidebar

    required property PageModel pages
    required property bool scanning
    required property bool followScan

    property alias currentIndex: list.currentIndex
    readonly property PageDelegate currentPage: list.currentItem as PageDelegate

    signal pageChosen()
    signal scanChosen()

    function refresh() {
        if (list.footerItem) {
            (list.footerItem as ScanningItem).refresh();
        }
    }

    Kirigami.Theme.colorSet: Kirigami.Theme.View
    Kirigami.Theme.inherit: false
    color: Kirigami.Theme.backgroundColor

    component Frame: Rectangle {
        property bool selected
        property bool hovered
        radius: Kirigami.Units.cornerRadius
        color: selected ? Kirigami.Theme.highlightColor : hovered ? Kirigami.Theme.alternateBackgroundColor : "transparent"
    }

    component PageDelegate: DropArea {
        id: item

        required property int index
        required property url source
        required property int turn
        required property int imageWidth
        required property int imageHeight
        required property int dpi
        required property bool cropped
        required property int pageId

        readonly property bool sideways: turn % 180 !== 0
        readonly property bool selected: ListView.isCurrentItem && !(sidebar.scanning && sidebar.followScan)
        readonly property real shownRatio: sideways ? imageHeight / imageWidth : imageWidth / imageHeight

        width: ListView.view.width
        height: card.height + Kirigami.Units.smallSpacing
        onEntered: drag => {
            const other = drag.source as PageDelegate;
            if (other && other !== item) {
                sidebar.pages.reorder(other.index, item.index);
            }
        }

        Frame {
            id: card

            width: item.width
            height: picture.height + number.height + Kirigami.Units.smallSpacing * 5
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top
            selected: item.selected
            hovered: mouse.containsMouse
            opacity: mouse.drag.active ? 0.85 : 1
            Accessible.role: Accessible.ListItem
            Accessible.name: qsTr("Page %1").arg(item.index + 1)

            Drag.active: mouse.drag.active
            Drag.source: item
            Drag.hotSpot.x: width / 2
            Drag.hotSpot.y: height / 2

            states: State {
                when: mouse.drag.active
                ParentChange { target: card; parent: list }
                AnchorChanges { target: card; anchors.horizontalCenter: undefined; anchors.top: undefined }
                PropertyChanges { card.z: 1 }
            }

            Item {
                id: picture
                readonly property real space: Kirigami.Units.gridUnit * 6
                width: Math.round(Math.min(space, space * 1.4 * item.shownRatio))
                height: Math.round(width / item.shownRatio)
                anchors.horizontalCenter: parent.horizontalCenter
                y: Kirigami.Units.smallSpacing * 2

                Rectangle {
                    anchors.fill: parent
                    visible: small.status !== Image.Ready
                    color: "#f4f4f4"
                }
                Image {
                    id: small
                    anchors.centerIn: parent
                    width: item.sideways ? parent.height : parent.width
                    height: item.sideways ? parent.width : parent.height
                    rotation: item.turn
                    source: item.source
                    sourceSize.width: Math.ceil(picture.space * Screen.devicePixelRatio)
                    asynchronous: true
                    retainWhileLoading: true
                }
            }
            QQC2.Label {
                id: number
                anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: Kirigami.Units.smallSpacing }
                text: item.index + 1
                color: item.selected ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.disabledTextColor
            }
            MouseArea {
                id: mouse
                anchors.fill: parent
                hoverEnabled: true
                drag.target: sidebar.pages.exporting ? null : card
                drag.axis: Drag.YAxis
                onPressed: {
                    list.forceActiveFocus();
                    list.currentIndex = item.index;
                    sidebar.pageChosen();
                }
            }
        }
    }

    component ScanningItem: Item {
        id: running

        function refresh() {
            live.refresh();
        }

        width: ListView.view.width
        height: sidebar.scanning ? frame.height : 0
        visible: sidebar.scanning

        Frame {
            id: frame
            width: parent.width
            height: sheet.height + label.height + Kirigami.Units.smallSpacing * 5
            selected: sidebar.followScan
            hovered: hover.hovered

            Rectangle {
                id: sheet
                anchors.horizontalCenter: parent.horizontalCenter
                y: Kirigami.Units.smallSpacing * 2
                width: Kirigami.Units.gridUnit * 6
                height: width / (live.ratio || 0.707)
                color: Kirigami.Theme.alternateBackgroundColor
                LivePreview {
                    id: live
                    pixels: Math.ceil(sheet.width * Screen.devicePixelRatio)
                    anchors.fill: parent
                }
            }
            QQC2.Label {
                id: label
                anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: Kirigami.Units.smallSpacing }
                text: sidebar.pages.count + 1
                color: sidebar.followScan ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.disabledTextColor
            }
            HoverHandler { id: hover }
            TapHandler { onTapped: sidebar.scanChosen() }
        }
    }

    QQC2.ScrollView {
        anchors.fill: parent
        QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff

        ListView {
            id: list
            clip: true
            focus: true
            topMargin: Kirigami.Units.smallSpacing
            bottomMargin: Kirigami.Units.smallSpacing
            leftMargin: Kirigami.Units.smallSpacing
            rightMargin: Kirigami.Units.smallSpacing
            // Keep a few pages around so that scrolling does not decode them again and again.
            cacheBuffer: height
            model: sidebar.pages
            delegate: PageDelegate { width: list.width - list.leftMargin - list.rightMargin }
            footer: ScanningItem { width: list.width - list.leftMargin - list.rightMargin }
            onCurrentIndexChanged: positionViewAtIndex(currentIndex, ListView.Contain)
            Accessible.role: Accessible.List
            Accessible.name: qsTr("Pages")

            Keys.onPressed: event => {
                const step = event.key === Qt.Key_Up ? -1 : event.key === Qt.Key_Down ? 1 : 0;
                const target = currentIndex + step;
                if (step === 0 || target < 0 || target >= count) {
                    return;
                }
                event.accepted = true;
                if (event.modifiers & Qt.ControlModifier) {
                    if (!sidebar.pages.exporting) {
                        sidebar.pages.reorder(currentIndex, target);
                    }
                } else {
                    currentIndex = target;
                    sidebar.pageChosen();
                }
            }
            moveDisplaced: Transition {
                NumberAnimation { properties: "y"; duration: Kirigami.Units.shortDuration }
            }
        }
    }

    Connections {
        target: sidebar
        function onScanningChanged() {
            if (sidebar.scanning && sidebar.followScan) {
                Qt.callLater(list.positionViewAtEnd);
            }
        }
    }
}
