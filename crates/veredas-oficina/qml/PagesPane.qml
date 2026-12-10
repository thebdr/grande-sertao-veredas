// The Pages pane (C-256): supervisão's host started on one of the project's supervisão files, the
// address it serves and its sessions read from the line it writes for a program, and each session's
// page opened as a tab of the window, by itself or at one of its views.
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Oficina

Rectangle {
    id: pane
    color: "#121214"

    // The project folder watched (the tree's).
    property string folder: ""
    onFolderChanged: if (folder.length > 0) pages.watch(folder)
    Component.onCompleted: if (folder.length > 0) pages.watch(folder)

    readonly property string phase: pages.phase
    // Where the host serves, its process and its sessions, for a test to read.
    readonly property string address: pages.address
    readonly property int pid: pages.pid
    readonly property string sessionsJson: pages.sessionsJson
    // Whether the list of files is open, for a test to read.
    readonly property bool listOpen: filePick.popup.visible
    readonly property string filesJson: JSON.stringify(pages.files)

    // Where the session `name`'s page (at `view`, or "" for its own) is opened, for a test to read.
    function pageAddress(name, view) {
        return pages.pageAddress(name, view);
    }

    // A session's page asked for: the window opens it as a tab.
    signal openPage(string name, string title, string url)

    // The page of the session `name`, at `view` when one is named ("" for its own), as its button
    // asks for it.
    function open(name, view) {
        const s = JSON.parse(pages.sessionsJson).find((x) => x[0] === name);
        if (s)
            pane.openPage(s[0], s[1], pages.pageAddress(s[0], view));
    }

    SupervisaoPages {
        id: pages
        objectName: "supervisaoPages"
    }

    // The application quitting (the window closed): the host stopped, waited for and killed if it
    // hangs, since nothing deletes this pane at the window's closing.
    Connections {
        target: Qt.application
        function onAboutToQuit() {
            pages.release();
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 4
        spacing: 6

        RowLayout {
            spacing: 6
            ComboBox {
                id: filePick
                objectName: "filePick"
                model: pages.files
                enabled: pages.phase !== "starting" && pages.phase !== "serving" && pages.phase !== "stopping"
                Layout.preferredWidth: 280
                // A file's name is drawn as its characters, markup or not (entry 34).
                contentItem: Text {
                    objectName: "filePickText"
                    leftPadding: 8
                    text: filePick.displayText
                    textFormat: Text.PlainText
                    color: "#E8E8EC"
                    verticalAlignment: Text.AlignVCenter
                    elide: Text.ElideRight
                }
                // Read again each time the list is opened (a file added, mended or removed since
                // the project opened), the file picked kept where it still is.
                Connections {
                    target: filePick.popup
                    function onAboutToShow() {
                        const picked = filePick.currentText;
                        pages.watch(pane.folder);
                        const at = pages.files.indexOf(picked);
                        filePick.currentIndex = at >= 0 ? at : (pages.files.length > 0 ? 0 : -1);
                    }
                }
                delegate: ItemDelegate {
                    required property int index
                    required property string modelData
                    width: filePick.width
                    contentItem: Text {
                        text: modelData
                        textFormat: Text.PlainText
                        color: "#E8E8EC"
                        elide: Text.ElideRight
                    }
                    highlighted: filePick.highlightedIndex === index
                }
            }
            Button {
                objectName: "startHost"
                text: qsTr("Start the host")
                visible: pages.phase !== "starting" && pages.phase !== "serving" && pages.phase !== "stopping"
                enabled: filePick.currentIndex >= 0
                onClicked: pages.start(filePick.currentText)
            }
            Button {
                objectName: "stopHost"
                text: qsTr("Stop the host")
                visible: pages.phase === "starting" || pages.phase === "serving"
                onClicked: pages.stop()
            }
            Text {
                objectName: "hostStatus"
                text: pages.status
                textFormat: Text.PlainText
                color: pages.phase === "failed" || pages.phase === "ended" ? "#FF8F8F" : "#E8E8EC"
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
        }

        // A supervisão host already serving the file's address, not started here (Q373): its
        // sessions offered, nothing stopped.
        Text {
            objectName: "foundHost"
            visible: pages.phase === "found"
            text: pages.found
            textFormat: Text.PlainText
            color: "#FFC864"
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }

        // Until the host joins the project's instance, its sessions are sessions of its own.
        Text {
            objectName: "secondSession"
            visible: pages.phase === "serving" || pages.phase === "found"
            text: qsTr("Its sessions are a second session on the same plant, with a write switch of its own, unseen by the users of the project's portal instance the Session pane shows, until the host joins that instance.")
            textFormat: Text.PlainText
            color: "#FFC864"
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }

        ListView {
            id: sessionList
            objectName: "sessions"
            model: JSON.parse(pages.sessionsJson)
            interactive: false
            implicitHeight: contentHeight
            Layout.fillWidth: true
            spacing: 2
            delegate: RowLayout {
                id: row
                required property int index
                required property var modelData
                objectName: "session" + index
                spacing: 6
                Text {
                    objectName: "sessionTitle"
                    text: qsTr("%1 (%2)").arg(row.modelData[1]).arg(row.modelData[0])
                    textFormat: Text.PlainText
                    color: "#D4D4DA"
                    Layout.preferredWidth: 220
                    elide: Text.ElideRight
                }
                Button {
                    objectName: "openPage"
                    text: qsTr("Open its page")
                    onClicked: pane.open(row.modelData[0], "")
                }
                Repeater {
                    model: [["layout", qsTr("Layout")], ["tables", qsTr("Tables")], ["series", qsTr("Series")], ["alarms", qsTr("Alarms")]]
                    Button {
                        required property var modelData
                        objectName: "view_" + modelData[0]
                        text: modelData[1]
                        onClicked: pane.open(row.modelData[0], modelData[0])
                    }
                }
            }
        }

        Item {
            Layout.fillHeight: true
        }
    }
}
