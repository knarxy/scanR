import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

/// An icon-only button. Its text appears as a tooltip and is read to users of screen readers.
QQC2.ToolButton {
    id: button

    display: QQC2.AbstractButton.IconOnly
    opacity: enabled ? 1 : 0.4
    Accessible.name: text
    QQC2.ToolTip.text: action?.shortcut ? qsTr("%1 (%2)").arg(text).arg(shortcutText.nativeText) : text
    QQC2.ToolTip.visible: hovered && enabled && !checked
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay

    Shortcut {
        id: shortcutText
        enabled: false
        sequences: button.action?.shortcut ? [button.action.shortcut] : []
    }
}
