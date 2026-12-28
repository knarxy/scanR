import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

/// A labelled slider from -100 to 100.
ColumnLayout {
    id: row

    required property string text
    required property int value

    signal moved(value: int)

    spacing: Kirigami.Units.smallSpacing
    Layout.fillWidth: true

    RowLayout {
        QQC2.Label {
            Layout.fillWidth: true
            text: row.text
        }
        QQC2.Label {
            text: (row.value > 0 ? "+" : "") + row.value
        }
    }
    QQC2.Slider {
        Accessible.name: row.text
        Layout.fillWidth: true
        from: -100
        to: 100
        value: row.value
        onMoved: row.moved(Math.round(value / 5) * 5)
        Keys.onLeftPressed: row.moved(Math.max(from, row.value - 5))
        Keys.onRightPressed: row.moved(Math.min(to, row.value + 5))
    }
}
