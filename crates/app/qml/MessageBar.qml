import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

/// A line below the tool bar that tells how something went. Notes disappear on their own, errors stay.
Rectangle {
    id: bar

    property string text: ""
    property bool error: false
    /// What the button of the message does: "", "undo", "open" or "search".
    property string offer: ""
    /// The saved file, for "open".
    property string file: ""

    signal undo()
    signal search()

    function show(message, isError, action, path) {
        text = message;
        error = isError;
        offer = action ?? "";
        file = path ?? "";
        visible = true;
        if (isError) {
            timer.stop();
        } else {
            timer.restart();
        }
    }

    visible: false
    implicitHeight: row.implicitHeight + Kirigami.Units.smallSpacing * 2
    color: error ? "#4a2422" : "#2e2e2e"
    Accessible.role: Accessible.AlertMessage
    Accessible.name: text

    Timer {
        id: timer
        interval: 8000
        onTriggered: bar.visible = false
    }

    RowLayout {
        id: row
        anchors { fill: parent; leftMargin: Kirigami.Units.largeSpacing; rightMargin: Kirigami.Units.smallSpacing }
        spacing: Kirigami.Units.smallSpacing

        QQC2.Label {
            Layout.fillWidth: true
            text: bar.text
            wrapMode: Text.Wrap
            maximumLineCount: 3
            elide: Text.ElideRight
        }
        QQC2.Button {
            visible: bar.offer !== ""
            text: bar.offer === "undo" ? qsTr("Undo") : bar.offer === "open" ? qsTr("Open") : qsTr("Search again")
            onClicked: {
                bar.visible = false;
                switch (bar.offer) {
                case "undo": bar.undo(); break;
                case "search": bar.search(); break;
                // The path may contain characters that mean something else in an address.
                case "open": Qt.openUrlExternally("file://" + bar.file.split("/").map(encodeURIComponent).join("/")); break;
                }
            }
        }
        ToolBarButton {
            text: qsTr("Close message")
            icon.source: "qrc:/scanr/icons/window-close.svg"
            onClicked: bar.visible = false
        }
    }
}
