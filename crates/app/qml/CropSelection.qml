pragma ComponentBehavior: Bound

import QtQuick
import org.kde.kirigami as Kirigami

/// A frame with handles to choose a part of the page. The edges are fractions of the page size.
Item {
    id: area

    property real startX: 0
    property real startY: 0
    property real endX: 1
    property real endY: 1

    readonly property bool changed: startX > 0 || startY > 0 || endX < 1 || endY < 1
    readonly property real smallest: 0.02

    function reset() {
        startX = 0;
        startY = 0;
        endX = 1;
        endY = 1;
    }

    component Shade: Rectangle {
        color: "black"
        opacity: 0.55
    }

    Shade { width: parent.width; height: frame.y }
    Shade { width: parent.width; y: frame.y + frame.height; height: parent.height - y }
    Shade { y: frame.y; height: frame.height; width: frame.x }
    Shade { y: frame.y; height: frame.height; x: frame.x + frame.width; width: parent.width - x }

    Rectangle {
        id: frame
        x: area.startX * area.width
        y: area.startY * area.height
        width: (area.endX - area.startX) * area.width
        height: (area.endY - area.startY) * area.height
        color: "transparent"
        border.color: "#2f2f2f"
        border.width: 1

        MouseArea {
            property point start
            property rect before
            anchors.fill: parent
            cursorShape: Qt.SizeAllCursor
            onPressed: mouse => {
                start = mapToItem(area, mouse.x, mouse.y);
                before = Qt.rect(area.startX, area.startY, area.endX - area.startX, area.endY - area.startY);
            }
            onPositionChanged: mouse => {
                const now = mapToItem(area, mouse.x, mouse.y);
                area.startX = Math.max(0, Math.min(1 - before.width, before.x + (now.x - start.x) / area.width));
                area.startY = Math.max(0, Math.min(1 - before.height, before.y + (now.y - start.y) / area.height));
                area.endX = area.startX + before.width;
                area.endY = area.startY + before.height;
            }
        }
    }

    Repeater {
        // Horizontal and vertical position of each handle: 0 start, 0.5 middle, 1 end.
        model: [[0, 0], [0.5, 0], [1, 0], [1, 0.5], [1, 1], [0.5, 1], [0, 1], [0, 0.5]]

        Rectangle {
            id: handle
            required property var modelData
            readonly property real h: modelData[0]
            readonly property real v: modelData[1]
            width: Kirigami.Units.gridUnit * 0.7
            height: width
            radius: width / 2
            x: frame.x + frame.width * h - width / 2
            y: frame.y + frame.height * v - height / 2
            color: "white"
            border.color: "#2f2f2f"

            MouseArea {
                anchors { fill: parent; margins: -Kirigami.Units.smallSpacing * 1.5 }
                cursorShape: handle.h === 0.5 ? Qt.SizeVerCursor : handle.v === 0.5 ? Qt.SizeHorCursor : handle.h === handle.v ? Qt.SizeFDiagCursor : Qt.SizeBDiagCursor
                onPositionChanged: mouse => {
                    const at = mapToItem(area, mouse.x, mouse.y);
                    const x = at.x / area.width;
                    const y = at.y / area.height;
                    if (handle.h === 0) area.startX = Math.max(0, Math.min(area.endX - area.smallest, x));
                    if (handle.h === 1) area.endX = Math.min(1, Math.max(area.startX + area.smallest, x));
                    if (handle.v === 0) area.startY = Math.max(0, Math.min(area.endY - area.smallest, y));
                    if (handle.v === 1) area.endY = Math.min(1, Math.max(area.startY + area.smallest, y));
                }
            }
        }
    }
}
