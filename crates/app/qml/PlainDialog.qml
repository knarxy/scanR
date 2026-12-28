import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

/// A dialog in the middle of the window with its title on top.
QQC2.Dialog {
    id: dialog

    parent: QQC2.Overlay.overlay
    anchors.centerIn: parent
    modal: true
    closePolicy: QQC2.Popup.CloseOnEscape
    padding: Kirigami.Units.largeSpacing * 2

    header: Kirigami.Heading {
        level: 2
        text: dialog.title
        leftPadding: dialog.padding
        rightPadding: dialog.padding
        topPadding: dialog.padding
    }
}
