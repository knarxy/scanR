import QtCore
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Dialogs as Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.scanr

PlainDialog {
    id: dialog

    required property PageModel pages
    required property int currentPage
    required property string documentName

    /// The folder used last. It may be gone, for example on a drive that is not connected.
    property string folder: ""
    readonly property bool validName: nameField.text.trim() !== "" && !nameField.text.includes("/")
    readonly property bool replaces: visible && validName && pages.fileExists(folder, nameField.text)
    readonly property var languageChoices: {
        const single = pages.languages.map(code => ({ value: code, text: languageName(code) }));
        if (single.length < 2 || single.length > 4) {
            return single;
        }
        // With a handful of languages the most useful choice is all of them. The system language goes first.
        const own = single.filter(l => l.value === ownLanguage).concat(single.filter(l => l.value !== ownLanguage));
        return [{ value: own.map(l => l.value).join("+"), text: own.map(l => l.text).join(" + ") }].concat(own);
    }
    readonly property string ownLanguage: ({ de: "deu", en: "eng", fr: "fra", es: "spa", it: "ita", nl: "nld", pl: "pol", pt: "por" })[Qt.locale().name.slice(0, 2)] ?? "eng"
    readonly property string language: languageChoices.some(l => l.value === store.language) ? store.language : (languageChoices[0]?.value ?? "")

    function localPath(url) {
        return decodeURIComponent(url.toString().replace(/^file:\/\//, ""));
    }

    function languageName(code) {
        switch (code) {
        case "deu": return qsTr("German");
        case "eng": return qsTr("English");
        case "fra": return qsTr("French");
        case "spa": return qsTr("Spanish");
        case "ita": return qsTr("Italian");
        case "nld": return qsTr("Dutch");
        case "pol": return qsTr("Polish");
        case "por": return qsTr("Portuguese");
        case "tur": return qsTr("Turkish");
        case "rus": return qsTr("Russian");
        default: return code;
        }
    }

    width: Kirigami.Units.gridUnit * 25
    title: qsTr("Save as PDF")

    onAboutToShow: {
        const home = localPath(StandardPaths.writableLocation(StandardPaths.HomeLocation));
        const documents = localPath(StandardPaths.writableLocation(StandardPaths.DocumentsLocation));
        folder = [store.folder, documents].find(f => f !== "" && pages.folderExists(f)) ?? home;
        nameField.text = documentName || qsTr("Scan %1").arg(new Date().toLocaleDateString(Qt.locale(), "yyyy-MM-dd")) + ".pdf";
        rangeBox.currentIndex = 0;
        firstBox.value = 1;
        lastBox.value = pages.count;
    }
    onOpened: {
        nameField.forceActiveFocus();
        nameField.select(0, nameField.text.replace(/\.pdf$/i, "").length);
    }
    onAccepted: {
        const range = [[0, pages.count - 1], [currentPage, currentPage], [firstBox.value - 1, lastBox.value - 1]][rangeBox.currentIndex];
        pages.exportPdf(folder, nameField.text, range[0], range[1], smallButton.checked, ocrBox.checked && ocrBox.enabled ? language : "");
    }

    Settings {
        id: store
        category: "Export"
        property string folder: ""
        property string language: ""
        property alias recognizeText: ocrBox.checked
        property alias small: smallButton.checked
    }

    Dialogs.FolderDialog {
        id: folderDialog
        title: qsTr("Choose folder")
        currentFolder: "file://" + dialog.folder.split("/").map(encodeURIComponent).join("/")
        onAccepted: {
            dialog.folder = dialog.localPath(selectedFolder);
            store.folder = dialog.folder;
        }
    }

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.largeSpacing * 1.5

        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing
            QQC2.Label { text: qsTr("File name") }
            QQC2.TextField {
                id: nameField
                Accessible.name: qsTr("File name")
                Layout.fillWidth: true
                onAccepted: if (dialog.validName) dialog.accept()
            }
            QQC2.Label {
                visible: dialog.replaces
                color: Kirigami.Theme.neutralTextColor
                text: qsTr("This file already exists and will be replaced.")
            }
        }
        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing
            QQC2.Label { text: qsTr("Folder") }
            RowLayout {
                QQC2.Label {
                    Layout.fillWidth: true
                    elide: Text.ElideMiddle
                    text: dialog.folder.replace(dialog.localPath(StandardPaths.writableLocation(StandardPaths.HomeLocation)), "~")
                }
                QQC2.Button {
                    text: qsTr("Choose…")
                    onClicked: folderDialog.open()
                }
            }
        }
        ColumnLayout {
            visible: dialog.pages.count > 1
            spacing: Kirigami.Units.smallSpacing
            QQC2.Label { text: qsTr("Pages") }
            RowLayout {
                QQC2.ComboBox {
                    id: rangeBox
                    Accessible.name: qsTr("Pages")
                    Layout.fillWidth: true
                    model: [qsTr("All (1–%1)").arg(dialog.pages.count), qsTr("Current page (%1)").arg(dialog.currentPage + 1), qsTr("Range")]
                }
                QQC2.SpinBox {
                    id: firstBox
                    Accessible.name: qsTr("First page")
                    visible: rangeBox.currentIndex === 2
                    from: 1
                    to: lastBox.value
                }
                QQC2.Label {
                    visible: rangeBox.currentIndex === 2
                    text: "–"
                }
                QQC2.SpinBox {
                    id: lastBox
                    Accessible.name: qsTr("Last page")
                    visible: rangeBox.currentIndex === 2
                    from: firstBox.value
                    to: Math.max(1, dialog.pages.count)
                }
            }
        }
        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing
            QQC2.Label { text: qsTr("Quality") }
            QQC2.RadioButton {
                checked: !smallButton.checked
                text: qsTr("Normal – exactly as scanned")
            }
            QQC2.RadioButton {
                id: smallButton
                text: qsTr("Small – for e-mail, about 150 dpi")
            }
        }
        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing
            QQC2.CheckBox {
                id: ocrBox
                enabled: dialog.languageChoices.length > 0
                text: qsTr("Recognize text, so that the PDF can be searched")
            }
            ChoiceBox {
                Accessible.name: qsTr("Language of the text")
                visible: ocrBox.enabled && dialog.languageChoices.length > 1
                enabled: ocrBox.checked
                Layout.fillWidth: true
                Layout.leftMargin: Kirigami.Units.gridUnit * 1.5
                model: dialog.languageChoices
                value: dialog.language
                onChosen: value => store.language = value
            }
            QQC2.Label {
                visible: !ocrBox.enabled
                color: Kirigami.Theme.disabledTextColor
                text: qsTr("This needs the program Tesseract with a language package.")
            }
        }
    }

    footer: QQC2.DialogButtonBox {
        PrimaryButton {
            text: dialog.replaces ? qsTr("Replace") : qsTr("Save")
            icon.source: "qrc:/scanr/icons/document-save.svg"
            darkIcon: "qrc:/scanr/icons/document-save-dark.svg"
            enabled: dialog.validName
            QQC2.DialogButtonBox.buttonRole: QQC2.DialogButtonBox.AcceptRole
        }
        QQC2.Button {
            text: qsTr("Cancel")
            QQC2.DialogButtonBox.buttonRole: QQC2.DialogButtonBox.RejectRole
        }
    }
}
