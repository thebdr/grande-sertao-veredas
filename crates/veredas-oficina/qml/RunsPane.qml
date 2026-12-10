// The Runs pane (C-257): a test of the project run live through comissionador's executable, its
// gated writes confirmed by their fingerprint first, the run followed step by step, its record kept,
// noted and signed; the record drawn as a PDF document where the person says (C-259). What the
// executable prints for a program and the record it keeps are read by the model; nothing of
// comissionador's is linked.
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Oficina

Rectangle {
    id: pane
    color: "#121214"

    // The project folder watched (the tree's).
    property string folder: ""
    onFolderChanged: if (folder.length > 0) runs.watch(folder)
    Component.onCompleted: if (folder.length > 0) runs.watch(folder)

    readonly property string phase: runs.phase
    // The tests listed, for a test to read.
    readonly property string testsJson: JSON.stringify(runs.tests)

    // The run's rows as drawn, for a test to read: set by `describe`.
    property string rowsJson: ""
    function describe() {
        const out = [];
        for (let i = 0; i < rowList.count; i++) {
            const item = rowList.itemAtIndex(i);
            if (item)
                out.push(item.drawn);
        }
        rowsJson = JSON.stringify(out);
    }

    // The pane scrolled to show the item named `name`, as a person scrolls to it.
    function reveal(name) {
        const find = (item) => {
            if (item.objectName === name)
                return item;
            for (let i = 0; i < item.children.length; i++) {
                const found = find(item.children[i]);
                if (found)
                    return found;
            }
            return null;
        };
        const target = find(column);
        if (!target)
            return false;
        const y = target.mapToItem(column, 0, 0).y;
        const flick = scroll.contentItem;
        flick.contentY = Math.max(0, Math.min(y, column.height - scroll.height));
        return true;
    }

    // The test picked, checked: its gated writes asked for.
    function checkTest(path) {
        runs.check(path);
    }

    TestRuns {
        id: runs
        objectName: "testRuns"
    }

    // Where the record kept is drawn, asked as a person saves a file (C-259): the documents'
    // folder and the test's id with the run's number offered.
    FileDialog {
        id: drawDialog
        title: qsTr("Draw the record as PDF")
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("PDF documents (*.pdf)")]
        defaultSuffix: "pdf"
        onAccepted: runs.draw(selectedFile)
    }
    function askDrawing() {
        const target = runs.drawTarget();
        const text = target.toString();
        drawDialog.currentFolder = text.substring(0, text.lastIndexOf("/"));
        drawDialog.selectedFile = target;
        drawDialog.open();
        // Qt Quick's own dialog (no system dialog offered) shows the file offered with its name
        // field empty, or holding the name typed at its last opening: the name put there, as a
        // save dialog offers it.
        const name = decodeURIComponent(text.substring(text.lastIndexOf("/") + 1));
        Qt.callLater(() => runs.offerName(pane, name));
    }
    // For a test: whether the dialog asks, and the file it offers.
    readonly property bool drawAsking: drawDialog.visible
    readonly property string drawOffered: drawDialog.selectedFile.toString()
    // A test's answer to the dialog, as a person's: the file offered, accepted.
    function acceptDrawing() {
        drawDialog.accept();
    }
    // A test's answer to the dialog, as a person's: the folder gone to and the file named, then
    // accepted. The dialog keeps its own selection while it is open: it is asked again on the file.
    function chooseDrawing(url) {
        drawDialog.reject();
        drawDialog.currentFolder = url.substring(0, url.lastIndexOf("/"));
        drawDialog.selectedFile = url;
        drawDialog.open();
        drawDialog.accept();
    }
    // For a test: the drawing asked at an address no dialog of this machine gives (a portal's
    // remote file).
    function drawAt(url) {
        runs.draw(url);
    }

    // The project's kept records, for a test to read.
    readonly property string recordsJson: runs.recordsJson
    readonly property var records: JSON.parse(runs.recordsJson)
    // The record picked, by its folder: kept through a new listing (which replaces the list and
    // would move a pick made by its place), cleared when the record is gone from it.
    property string pickedFolder: ""
    onRecordsChanged: Qt.callLater(pane.restorePick)
    function restorePick() {
        const at = records.findIndex((r) => r.folder === pickedFolder);
        if (at < 0)
            pickedFolder = "";
        recordPick.currentIndex = at;
        // The list open as it was replaced: its highlight still at the old place, where Return
        // would pick another record. Opened again, it highlights the pick (no listing for that).
        // A list closing (its style's closing transition still showing it) stays closed; one still
        // opening (its style's opening transition) is opened again once fully open.
        if (recordPick.popup.visible && !pane.listClosing) {
            if (recordPick.popup.opened)
                pane.reopenList();
            else
                pane.reopenWhenOpen = true;
        }
    }
    function reopenList() {
        pane.reopening = true;
        recordPick.popup.close();
        recordPick.popup.open();
    }
    property bool reopening: false
    property bool reopenWhenOpen: false
    property bool listClosing: false
    // A person's pick in the list, as `activated` makes it (for a test too).
    function pick(index) {
        recordPick.currentIndex = index;
        pickedFolder = index >= 0 && index < records.length ? records[index].folder : "";
    }
    // Whether the pane is busy with a test: no record opens then.
    readonly property bool busy: runs.phase === "running" || runs.phase === "checking" || runs.phase === "waiting"
    // For a test: a record opened by a folder no list gives (the pane's guard against one).
    function openRecordAt(folder) {
        runs.openRecord(folder);
    }
    // Whether the records' list is open, for a test to wait on.
    readonly property bool recordsOpen: recordPick.popup.visible

    ScrollView {
        id: scroll
        anchors.fill: parent
        anchors.margins: 4
        contentWidth: availableWidth

        ColumnLayout {
            id: column
            width: pane.width - 8
            spacing: 6

            RowLayout {
                spacing: 6
                ComboBox {
                    id: testPick
                    objectName: "testPick"
                    model: runs.tests
                    enabled: runs.phase !== "running"
                    Layout.preferredWidth: 280
                }
                Button {
                    objectName: "checkRun"
                    text: qsTr("Check its writes")
                    enabled: testPick.currentIndex >= 0 && runs.phase !== "running" && runs.phase !== "checking"
                    onClicked: runs.check(testPick.currentText)
                }
                Text {
                    objectName: "runStatus"
                    text: runs.status
                    textFormat: Text.PlainText
                    color: "#E8E8EC"
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
            }

            // The project's kept records (C-260): one opened becomes the pane's record, noted,
            // signed and drawn as a run's kept one is; the list read again each time it opens.
            RowLayout {
                spacing: 6
                ComboBox {
                    id: recordPick
                    objectName: "recordPick"
                    model: pane.records
                    textRole: "said"
                    enabled: !pane.busy
                    onActivated: (index) => pane.pick(index)
                    // For a test: where the open list's highlight stands.
                    readonly property int highlighted: highlightedIndex
                    displayText: currentIndex >= 0 ? currentText : qsTr("The project's records")
                    Layout.preferredWidth: 280
                    // The list read again each time it is opened, so a record kept or signed since
                    // shows as it stands.
                    Connections {
                        target: recordPick.popup
                        function onAboutToShow() {
                            pane.listClosing = false;
                            if (pane.reopening)
                                pane.reopening = false;
                            else
                                runs.listRecords();
                        }
                        function onAboutToHide() {
                            pane.listClosing = true;
                            pane.reopenWhenOpen = false;
                        }
                        function onOpened() {
                            if (pane.reopenWhenOpen) {
                                pane.reopenWhenOpen = false;
                                pane.reopenList();
                            }
                        }
                    }
                    contentItem: Text {
                        objectName: "recordPickText"
                        leftPadding: 8
                        text: recordPick.displayText
                        textFormat: Text.PlainText
                        color: "#E8E8EC"
                        verticalAlignment: Text.AlignVCenter
                        elide: Text.ElideRight
                    }
                    delegate: ItemDelegate {
                        width: recordPick.width
                        contentItem: Text {
                            text: modelData.said
                            textFormat: Text.PlainText
                            color: modelData.read ? "#E8E8EC" : "#FF8F8F"
                            elide: Text.ElideRight
                        }
                    }
                }
                Button {
                    objectName: "openRecord"
                    text: qsTr("Open the record")
                    enabled: pane.pickedFolder.length > 0 && !pane.busy
                    onClicked: runs.openRecord(pane.pickedFolder)
                }
            }

            // Its writes, to confirm before it runs.
            ColumnLayout {
                objectName: "confirmation"
                visible: runs.phase === "confirm" || runs.phase === "ready"
                spacing: 2
                Layout.fillWidth: true
                Text {
                    objectName: "confirmHeading"
                    text: runs.phase === "confirm" ? qsTr("Its gated writes, and the session's automatic replies the switch lets through:")
                        : (JSON.parse(runs.writesJson).length > 0 ? qsTr("Its gated writes and the session's replies: the project arms its switch itself, so none is confirmed.") : qsTr("It writes nothing to confirm."))
                    textFormat: Text.PlainText
                    color: "#C8C8CE"
                }
                Repeater {
                    model: JSON.parse(runs.writesJson)
                    Text {
                        required property int index
                        required property string modelData
                        objectName: "write" + index
                        text: modelData
                        textFormat: Text.PlainText
                        color: "#FFC864"
                        font.family: "monospace"
                    }
                }
                Repeater {
                    model: JSON.parse(runs.repliesJson)
                    Text {
                        required property int index
                        required property string modelData
                        objectName: "reply" + index
                        text: modelData
                        textFormat: Text.PlainText
                        color: "#C8A050"
                        font.family: "monospace"
                    }
                }
                Text {
                    objectName: "confirmFingerprint"
                    text: runs.fingerprint.length > 0 ? qsTr("confirmed as %1").arg(runs.fingerprint) : ""
                    visible: text.length > 0
                    textFormat: Text.PlainText
                    color: "#9A9AA3"
                    font.family: "monospace"
                }
                // What the confirmation does not cover (Q324, with the architect).
                Text {
                    objectName: "confirmLimit"
                    visible: runs.phase === "confirm"
                    text: qsTr("While the run holds the instance's write switch, its other members' writes reach the plant too; this list does not name them.") + " " + runs.members
                    textFormat: Text.PlainText
                    color: "#FF8F8F"
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                }
                Button {
                    objectName: "confirmRun"
                    visible: runs.phase === "confirm"
                    text: qsTr("Confirm and run")
                    onClicked: runs.run()
                }
                Button {
                    objectName: "startRun"
                    visible: runs.phase === "ready"
                    text: qsTr("Run")
                    onClicked: runs.run()
                }
            }

            Text {
                objectName: "runProblems"
                text: runs.problems
                visible: text.length > 0
                textFormat: Text.PlainText
                color: "#FF8F8F"
                font.family: "monospace"
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }

            // A refusal's reasons, each with its kind.
            Text {
                objectName: "runRefusals"
                text: JSON.parse(runs.refusalsJson).map((r) => r[0] + ": " + r[1]).join("\n")
                visible: text.length > 0
                textFormat: Text.PlainText
                color: "#FF8F8F"
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }

            // Refused because the run would hold the switch over an instance running other files
            // than it read (`edited_hold`): the instance restarted on the saved files, then the run.
            Button {
                objectName: "restartAndRun"
                visible: runs.phase === "held"
                text: qsTr("Restart the instance on the saved files and run")
                onClicked: runs.restartAndRun()
            }
            // Refused for its project (one that does not load, or files changed while the run read
            // them), or `edited` (files saved after it read them among the cases): the same run again.
            Button {
                objectName: "runAgain"
                visible: runs.phase === "again" || runs.phase === "edited"
                text: qsTr("Run again")
                onClicked: runs.runAgain()
            }
            Button {
                objectName: "stopWaiting"
                visible: runs.phase === "waiting"
                text: qsTr("Stop waiting")
                onClicked: runs.stopWaiting()
            }
            // Refused for an instance running other files than the run read, the run holding no
            // switch (`edited`): run on it as it runs.
            Button {
                objectName: "runAsItRuns"
                visible: runs.phase === "edited"
                text: qsTr("Run on the instance as it runs")
                onClicked: runs.runAsItRuns()
            }

            Text {
                objectName: "runInstance"
                text: runs.instance
                visible: text.length > 0
                textFormat: Text.PlainText
                color: "#9A9AA3"
            }

            RowLayout {
                visible: runs.phase === "running"
                Button {
                    objectName: "stopRun"
                    text: qsTr("Stop")
                    onClicked: runs.stop()
                }
            }

            // The run, step by step.
            ListView {
                id: rowList
                objectName: "runRows"
                model: runs
                interactive: false
                implicitHeight: contentHeight
                Layout.fillWidth: true
                delegate: RowLayout {
                    id: runRow
                    required property int index
                    required property string kind
                    required property string step
                    required property int attempt
                    required property string text
                    required property string state
                    required property string detail
                    required property string moments
                    objectName: "runRow" + index
                    readonly property var drawn: [kind, step, attempt, text, state, detail, moments]
                    width: rowList.width
                    spacing: 8
                    Text {
                        text: runRow.kind === "step" ? qsTr("step %1 (attempt %2)").arg(runRow.step).arg(runRow.attempt) : "  " + runRow.kind + " " + runRow.text
                        textFormat: Text.PlainText
                        color: "#D4D4DA"
                        font.family: "monospace"
                        Layout.preferredWidth: rowList.width * 0.4
                        elide: Text.ElideRight
                    }
                    Text {
                        text: runRow.state
                        textFormat: Text.PlainText
                        color: runRow.state === "pass" || runRow.state === "done" ? "#7FD48A" : (runRow.state === "under way" ? "#FFC864" : "#FF8F8F")
                        Layout.preferredWidth: 90
                    }
                    Text {
                        text: runRow.detail + (runRow.moments.length > 0 ? "  " + runRow.moments : "")
                        textFormat: Text.PlainText
                        color: "#9A9AA3"
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                }
            }

            Text {
                objectName: "runVerdict"
                text: runs.verdict
                visible: text.length > 0
                textFormat: Text.PlainText
                color: runs.verdict.startsWith("passed") ? "#7FD48A" : "#FF8F8F"
                font.bold: true
            }
            Text {
                objectName: "runNotKept"
                text: runs.notKept.length > 0 ? qsTr("not kept: %1").arg(runs.notKept) : ""
                visible: text.length > 0
                textFormat: Text.PlainText
                color: "#FF8F8F"
            }

            // The record kept: noted and signed.
            ColumnLayout {
                objectName: "record"
                visible: runs.kept.length > 0
                spacing: 4
                Layout.fillWidth: true
                Text {
                    objectName: "runKept"
                    text: qsTr("kept in %1").arg(runs.kept)
                    textFormat: Text.PlainText
                    color: "#C8C8CE"
                }
                RowLayout {
                    TextField {
                        id: noteText
                        objectName: "recordNote"
                        placeholderText: qsTr("The tester's note")
                        Layout.fillWidth: true
                    }
                    Button {
                        objectName: "setNote"
                        text: qsTr("Set the note")
                        onClicked: runs.noteRecord(noteText.text)
                    }
                }
                RowLayout {
                    ComboBox {
                        id: signRole
                        objectName: "signRole"
                        model: ["tester", "witness"]
                    }
                    TextField {
                        id: signName
                        objectName: "signName"
                        placeholderText: qsTr("Name, as signed")
                        Layout.fillWidth: true
                    }
                    Button {
                        objectName: "signRecord"
                        text: qsTr("Sign")
                        onClicked: runs.sign(signRole.currentText, signName.text)
                    }
                }
                Text {
                    objectName: "recordStanding"
                    text: runs.standing + (runs.awaiting.length > 0 ? "" : "")
                    textFormat: Text.PlainText
                    color: "#E8E8EC"
                }
                Text {
                    objectName: "recordSignatures"
                    text: JSON.parse(runs.signaturesJson).map((s) => s[0] + ": " + s[1] + ", " + s[2]).join("\n")
                    visible: text.length > 0
                    textFormat: Text.PlainText
                    color: "#C8C8CE"
                }
                Text {
                    objectName: "recordNoteShown"
                    text: runs.note
                    visible: text.length > 0
                    textFormat: Text.PlainText
                    color: "#C8C8CE"
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                }
                Text {
                    objectName: "recordError"
                    text: runs.recordError
                    visible: text.length > 0
                    textFormat: Text.PlainText
                    color: "#FF8F8F"
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                }
                // The record drawn as a document, where the person says (C-259).
                RowLayout {
                    Button {
                        objectName: "drawRecord"
                        text: qsTr("Draw as PDF…")
                        enabled: !runs.drawing
                        onClicked: pane.askDrawing()
                    }
                    Text {
                        objectName: "drawStatus"
                        text: runs.drawn
                        visible: text.length > 0
                        textFormat: Text.PlainText
                        color: runs.drawn.startsWith("not drawn") ? "#FF8F8F" : "#C8C8CE"
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                    }
                }
            }
        }
    }
}
