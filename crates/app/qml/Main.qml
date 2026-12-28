pragma ComponentBehavior: Bound

import QtCore
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.scanr

QQC2.ApplicationWindow {
    id: window

    property string documentName: ""
    /// What to do once the pages are saved or discarded: "", "close" or "new".
    property string afterwards: ""
    property bool leaving: false

    readonly property var paperSizes: [
        { text: "A4", value: "A4", width: 210, height: 297 },
        { text: "A5", value: "A5", width: 148, height: 210 },
        { text: "A6", value: "A6", width: 105, height: 148 },
        { text: "Letter", value: "Letter", width: 215.9, height: 279.4 },
        { text: "Legal", value: "Legal", width: 215.9, height: 355.6 },
        { text: qsTr("Full area"), value: "full", width: 0, height: 0 }
    ].filter(p => backend.areaWidth === 0 || (p.width <= backend.areaWidth + 1 && p.height <= backend.areaHeight + 1))

    // Until the scanner has answered, the choices only contain the remembered setting.
    readonly property var modes: backend.modes.length > 0 ? backend.modes : [scanStore.mode]
    readonly property var resolutions: backend.resolutions.length > 0 ? backend.resolutions : [scanStore.resolution]

    // Settings the selected scanner does not offer fall back to something close.
    readonly property string mode: modes.includes(scanStore.mode) ? scanStore.mode : modes[0]
    readonly property int resolution: resolutions.reduce((best, r) => Math.abs(r - scanStore.resolution) < Math.abs(best - scanStore.resolution) ? r : best, resolutions[0])
    readonly property string source: backend.sources.includes(scanStore.source) ? scanStore.source : (backend.sources[0] ?? "")
    readonly property var paper: paperSizes.find(p => p.value === scanStore.paper) ?? paperSizes[0]

    readonly property bool idle: !backend.scanning && !pageModel.exporting

    function errorText(code, detail) {
        switch (code) {
        case "no-device": return qsTr("No scanner found. Is it switched on and connected?");
        case "busy": return qsTr("The scanner is being used by another program.");
        case "access-denied": return qsTr("You are not allowed to use this scanner.");
        case "cover-open": return qsTr("The cover of the scanner is open.");
        case "jam": return qsTr("Paper is jammed in the document feeder.");
        case "feeder-empty": return qsTr("There is no paper in the document feeder.");
        case "disconnected": return qsTr("The connection to the scanner was lost.");
        case "unsupported": return qsTr("The scanner sends an image format that is not supported (%1).").arg(detail);
        case "ocr": return detail === "not-installed" ? qsTr("Text recognition needs the program Tesseract, which is not installed.")
                                                      : qsTr("Text recognition failed: %1").arg(detail);
        case "io": return qsTr("The file could not be written: %1").arg(detail);
        case "image": return qsTr("The page could not be processed: %1").arg(detail);
        default: return qsTr("The scanner reports an error: %1").arg(detail);
        }
    }

    function showError(code, detail) {
        message.show(errorText(code, detail), true, backend.ready ? "" : "search");
    }

    function startScan() {
        message.visible = false;
        pageView.cropping = false;
        pageView.followScan = true;
        backend.scan(mode, resolution, source, paper?.width ?? 0, paper?.height ?? 0, scanStore.brightness, scanStore.contrast);
    }

    function selectDevice(name) {
        scanStore.device = name;
        const known = backend.deviceNames.indexOf(name);
        if (known >= 0) {
            scanStore.deviceLabel = backend.deviceLabels[known];
        }
        backend.select(name);
    }

    function removePage() {
        if (pageList.currentIndex >= 0) {
            pageModel.remove(pageList.currentIndex);
            message.show(qsTr("Page deleted."), false, "undo");
        }
    }

    function finishAfterwards() {
        const next = afterwards;
        afterwards = "";
        if (next === "close") {
            leaving = true;
            window.close();
        } else if (next === "new") {
            pageModel.clear();
            documentName = "";
            message.visible = false;
        }
    }

    function leave(next) {
        afterwards = next;
        if (pageModel.modified) {
            unsavedDialog.open();
        } else {
            finishAfterwards();
        }
    }

    title: qsTr("%1 — scanR").arg((documentName || qsTr("New document")) + (pageModel.modified ? "*" : ""))
    width: 1120
    height: 740
    minimumWidth: Math.ceil(toolBar.implicitWidth)
    minimumHeight: 520
    visible: true

    onClosing: close => {
        if (pageModel.exporting) {
            close.accepted = false;
            afterwards = "close";
        } else if (!leaving && pageModel.modified) {
            close.accepted = false;
            leave("close");
        }
    }

    Component.onCompleted: {
        pageModel.loadLanguages();
        if (scanStore.device) {
            backend.select(scanStore.device);
        } else {
            backend.search();
        }
    }

    Settings {
        id: scanStore
        category: "Scan"
        property string device: ""
        property string deviceLabel: ""
        property string mode: "color"
        property int resolution: 300
        property string source: ""
        property string paper: "A4"
        property int brightness: 0
        property int contrast: 0
    }

    Settings {
        category: "Window"
        property alias width: window.width
        property alias height: window.height
    }

    PageModel {
        id: pageModel
        onFailed: (code, detail) => {
            window.afterwards = "";
            window.showError(code, detail);
        }
        onSaved: (path, complete) => {
            if (complete) {
                window.documentName = path.replace(/^.*\//, "");
            }
            message.show(qsTr("Saved as %1").arg(path), false, "open", path);
            // After saving only some of the pages the window stays open, so that the others are not lost.
            if (pageModel.modified) {
                window.afterwards = "";
            } else {
                window.finishAfterwards();
            }
        }
    }

    ScannerBackend {
        id: backend
        property bool automatic: true
        onFailed: (code, detail) => {
            // The remembered scanner is gone: look once whether there is another one.
            if (code === "no-device" && !ready && !searching && automatic) {
                automatic = false;
                search();
            } else {
                window.showError(code, detail);
            }
        }
        onReadyChanged: {
            if (ready) {
                automatic = true;
            }
        }
        onSearched: {
            if (deviceNames.length > 0 && !ready) {
                window.selectDevice(deviceNames.includes(scanStore.device) ? scanStore.device : deviceNames[0]);
            } else if (deviceNames.includes(device)) {
                scanStore.deviceLabel = deviceLabels[deviceNames.indexOf(device)];
            }
        }
        onPreviewChanged: {
            pageView.refresh();
            pageList.refresh();
        }
        onPageScanned: (path, width, height, dpi, format) => {
            pageModel.append(path, width, height, dpi, format);
            if (pageView.followScan) {
                pageView.settle();
                pageList.currentIndex = pageModel.count - 1;
            }
        }
    }

    QQC2.Action {
        id: scanAction
        text: backend.scanning ? qsTr("Cancel") : qsTr("Scan")
        icon.source: backend.scanning ? "qrc:/scanr/icons/dialog-cancel.svg" : "qrc:/scanr/icons/scan.svg"
        shortcut: "Ctrl+Return"
        enabled: backend.scanning ? !backend.stopping : backend.ready && window.idle
        onTriggered: backend.scanning ? backend.stop() : window.startScan()
    }
    QQC2.Action {
        id: newAction
        text: qsTr("New document")
        icon.source: "qrc:/scanr/icons/document-new.svg"
        shortcut: StandardKey.New
        enabled: window.idle && pageModel.count > 0
        onTriggered: window.leave("new")
    }
    QQC2.Action {
        id: saveAction
        text: qsTr("Save PDF…")
        icon.source: "qrc:/scanr/icons/document-save.svg"
        shortcut: StandardKey.Save
        enabled: window.idle && pageModel.count > 0
        onTriggered: saveDialog.open()
    }
    QQC2.Action {
        id: quitAction
        text: qsTr("Quit")
        shortcut: StandardKey.Quit
        onTriggered: window.close()
    }
    QQC2.Action {
        id: rotateLeftAction
        text: qsTr("Rotate left")
        icon.source: "qrc:/scanr/icons/object-rotate-left.svg"
        shortcut: "Ctrl+Shift+L"
        enabled: pageView.hasPage && !pageModel.exporting
        onTriggered: pageModel.rotate(pageList.currentIndex, -90)
    }
    QQC2.Action {
        id: rotateRightAction
        text: qsTr("Rotate right")
        icon.source: "qrc:/scanr/icons/object-rotate-right.svg"
        shortcut: "Ctrl+Shift+R"
        enabled: pageView.hasPage && !pageModel.exporting
        onTriggered: pageModel.rotate(pageList.currentIndex, 90)
    }
    QQC2.Action {
        id: cropAction
        text: qsTr("Crop")
        icon.source: "qrc:/scanr/icons/transform-crop.svg"
        checkable: true
        checked: pageView.cropping
        enabled: pageView.hasPage && !pageModel.exporting && !pageModel.cropping
        onTriggered: pageView.cropping = !pageView.cropping
    }
    QQC2.Action {
        id: undoCropAction
        text: qsTr("Undo cropping")
        enabled: pageView.hasPage && !pageModel.exporting && (pageList.currentPage?.cropped ?? false)
        onTriggered: pageModel.undoCrop(pageList.currentIndex)
    }
    QQC2.Action {
        id: deleteAction
        text: qsTr("Delete page")
        icon.source: "qrc:/scanr/icons/edit-delete.svg"
        shortcut: StandardKey.Delete
        enabled: pageView.hasPage && !pageModel.exporting
        onTriggered: window.removePage()
    }
    QQC2.Action {
        id: zoomInAction
        text: qsTr("Zoom in")
        icon.source: "qrc:/scanr/icons/zoom-in.svg"
        shortcut: StandardKey.ZoomIn
        enabled: pageView.hasPage
        onTriggered: pageView.zoomBy(1.25)
    }
    QQC2.Action {
        id: zoomOutAction
        text: qsTr("Zoom out")
        icon.source: "qrc:/scanr/icons/zoom-out.svg"
        shortcut: StandardKey.ZoomOut
        enabled: pageView.hasPage
        onTriggered: pageView.zoomBy(0.8)
    }
    QQC2.Action {
        id: zoomFitAction
        text: qsTr("Fit to window")
        icon.source: "qrc:/scanr/icons/zoom-fit-best.svg"
        shortcut: "Ctrl+0"
        enabled: pageView.hasPage
        onTriggered: pageView.zoom = 0
    }
    Shortcut {
        sequence: "Escape"
        enabled: pageView.cropping || backend.scanning
        onActivated: pageView.cropping ? pageView.cropping = false : backend.stop()
    }

    menuBar: QQC2.MenuBar {
        QQC2.Menu {
            title: qsTr("&File")
            QQC2.MenuItem { action: newAction }
            QQC2.MenuItem { action: saveAction }
            QQC2.MenuSeparator {}
            QQC2.MenuItem { action: quitAction }
        }
        QQC2.Menu {
            title: qsTr("&Page")
            QQC2.MenuItem { action: rotateLeftAction }
            QQC2.MenuItem { action: rotateRightAction }
            QQC2.MenuItem { action: cropAction }
            QQC2.MenuItem { action: undoCropAction }
            QQC2.MenuSeparator {}
            QQC2.MenuItem { action: deleteAction }
        }
        QQC2.Menu {
            title: qsTr("&View")
            QQC2.MenuItem { action: zoomInAction }
            QQC2.MenuItem { action: zoomOutAction }
            QQC2.MenuItem { action: zoomFitAction }
        }
        QQC2.Menu {
            title: qsTr("&Scanner")
            QQC2.MenuItem { action: scanAction }
            QQC2.MenuItem {
                text: qsTr("Scan settings…")
                onTriggered: optionsButton.openOptions()
            }
            QQC2.MenuSeparator {}
            QQC2.MenuItem {
                text: qsTr("Search for scanners")
                enabled: window.idle && !backend.searching
                onTriggered: backend.search()
            }
        }
    }

    header: QQC2.ToolBar {
        id: toolBar
        contentItem: RowLayout {
            spacing: Kirigami.Units.smallSpacing

            PrimaryButton {
                action: scanAction
                primary: !backend.scanning
                darkIcon: "qrc:/scanr/icons/scan-dark.svg"
                Layout.preferredWidth: Math.max(implicitWidth, Kirigami.Units.gridUnit * 6.5)
                Layout.rightMargin: Kirigami.Units.smallSpacing
            }
            ChoiceBox {
                Accessible.name: qsTr("Color mode")
                enabled: backend.ready && window.idle
                model: window.modes.map(m => ({ value: m, text: m === "color" ? qsTr("Color") : m === "gray" ? qsTr("Grayscale") : qsTr("Black and white") }))
                value: window.mode
                onChosen: value => scanStore.mode = value
            }
            ChoiceBox {
                Accessible.name: qsTr("Resolution")
                enabled: backend.ready && window.idle
                model: window.resolutions.map(r => ({ value: r, text: qsTr("%1 dpi").arg(r) }))
                value: window.resolution
                onChosen: value => scanStore.resolution = value
            }
            ChoiceBox {
                Accessible.name: qsTr("Paper size")
                enabled: backend.ready && window.idle
                model: window.paperSizes
                value: window.paper?.value
                onChosen: value => scanStore.paper = value
            }
            ToolBarButton {
                id: optionsButton
                function openOptions() { options.open(); }
                text: qsTr("More scan settings")
                icon.source: "qrc:/scanr/icons/settings-configure.svg"
                checked: options.visible
                enabled: window.idle
                onClicked: options.visible ? options.close() : options.open()

                ScanOptions {
                    id: options
                    y: optionsButton.height + Kirigami.Units.smallSpacing
                    scanner: backend
                    store: scanStore
                    source: window.source
                    onDeviceChosen: name => window.selectDevice(name)
                }
            }

            Item { Layout.fillWidth: true }

            ToolBarButton { action: rotateLeftAction }
            ToolBarButton { action: rotateRightAction }
            ToolBarButton { action: cropAction }
            ToolBarButton { action: deleteAction }
            QQC2.ToolSeparator {}
            QQC2.Button { action: saveAction }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        MessageBar {
            id: message
            Layout.fillWidth: true
            onUndo: pageList.currentIndex = pageModel.undoRemove()
            onSearch: backend.search()
        }

        RowLayout {
            spacing: 0
            Layout.fillWidth: true
            Layout.fillHeight: true

            PageList {
                id: pageList
                Layout.fillHeight: true
                Layout.preferredWidth: Kirigami.Units.gridUnit * 8.5
                pages: pageModel
                scanning: backend.scanning && backend.progress < 1
                followScan: pageView.followScan
                onPageChosen: {
                    pageView.followScan = false;
                    pageView.cropping = false;
                }
                onScanChosen: pageView.followScan = true
            }
            Kirigami.Separator { Layout.fillHeight: true }
            PageView {
                id: pageView
                Layout.fillWidth: true
                Layout.fillHeight: true
                page: pageList.currentPage
                scanning: backend.scanning
                progress: backend.progress
                emptyText: pageModel.count > 0 ? "" : backend.ready ? qsTr("No pages yet") : (backend.searching || backend.connecting) ? qsTr("Looking for the scanner…") : qsTr("No scanner connected")
                emptyHint: backend.ready && pageModel.count === 0 ? qsTr("Place a document on the scanner and click “Scan”.") : ""
                onCropRequested: (x, y, width, height) => pageModel.crop(pageList.currentIndex, x, y, width, height)
            }
        }
    }

    footer: StatusBar {
        scanner: backend
        pages: pageModel
        view: pageView
        page: pageList.currentPage
        number: pageList.currentIndex + 1
        deviceLabel: scanStore.deviceLabel
        zoomActions: [zoomOutAction, zoomFitAction, zoomInAction]
    }

    SaveDialog {
        id: saveDialog
        pages: pageModel
        currentPage: pageList.currentIndex
        documentName: window.documentName
        onRejected: window.afterwards = ""
    }

    PlainDialog {
        id: unsavedDialog
        width: Kirigami.Units.gridUnit * 23
        title: qsTr("Unsaved pages")
        contentItem: QQC2.Label {
            wrapMode: Text.Wrap
            text: qsTr("Do you want to save the scanned pages as a PDF?")
        }
        footer: QQC2.DialogButtonBox {
            PrimaryButton {
                text: qsTr("Save…")
                QQC2.DialogButtonBox.buttonRole: QQC2.DialogButtonBox.AcceptRole
            }
            QQC2.Button {
                text: qsTr("Discard")
                QQC2.DialogButtonBox.buttonRole: QQC2.DialogButtonBox.DestructiveRole
            }
            QQC2.Button {
                text: qsTr("Cancel")
                QQC2.DialogButtonBox.buttonRole: QQC2.DialogButtonBox.RejectRole
            }
        }
        onAccepted: saveDialog.open()
        onDiscarded: {
            close();
            window.finishAfterwards();
        }
        onRejected: window.afterwards = ""
    }
}
