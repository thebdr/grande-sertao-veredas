// The logs pane (C-255): the project's logs' lines as they arrive, matched or not, followed or
// paused, filtered, copied. Its lines come from the project's portal instance, joined (started
// when none runs) when a person asks.
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Oficina

Rectangle {
    id: pane
    color: "#121214"

    // The project folder whose logs are trailed (the tree's).
    property string folder: ""
    // What the last copy put on the clipboard, for a test to read.
    property string lastCopied: ""
    // The filter's choices, kept whatever the boxes' lists become as rules and logs arrive.
    property string matchedChoice: "all"
    property string sourceChoice: ""
    // How many lines the trail holds at most, for a test to read (the model is no item).
    readonly property int capacity: trail.capacity
    // The rows as drawn, for a test to read: set by `describe`.
    property string rowsJson: ""
    // The selection, kept by the trail on its lines as rows come and go: its first and last rows
    // now, -1 for none.
    readonly property int anchorRow: trail.anchorRow
    readonly property int currentRow: trail.currentRow
    // The trail itself, whose newest lines the capture-rule tester tries (C-263).
    readonly property LogTrail logTrail: trail

    function describe() {
        const out = [];
        for (let i = 0; i < list.count; i++) {
            const item = list.itemAtIndex(i);
            if (item)
                out.push([item.kind, item.source, item.text, item.rules, item.arrival, item.textFormat, item.drawnTime, item.drawnLog, item.drawnRules, item.drawnText]);
        }
        rowsJson = JSON.stringify(out);
    }

    // What a click and a shift-click select: the rows from `first` to `last`.
    function select(first, last) {
        trail.select(first, last);
    }

    // Every row of the model in order, drawn or not (the view draws those in sight): log, text,
    // arrival, for a test to read.
    property string allRowsJson: ""
    function describeAll() {
        const out = [];
        for (let i = 0; i < trail.rowCount(); i++) {
            const ix = trail.index(i, 0);
            out.push([trail.data(ix, 257), trail.data(ix, 261), trail.data(ix, 259)]);
        }
        allRowsJson = JSON.stringify(out);
    }

    // Where each log's line stream last opened, for a test to read: set by `describeStreams`.
    property string streamsJson: ""
    function describeStreams() {
        streamsJson = JSON.stringify(trail.streams);
    }

    function applyFilter() {
        trail.setFilter(filterText.text, caseBox.checked, matchedChoice, sourceChoice);
    }

    // The selected rows on the clipboard, as the trail writes them.
    function copyRows(context) {
        if (anchorRow < 0)
            return;
        lastCopied = trail.copy(context);
    }

    function followEnd() {
        if (trail.following)
            list.positionViewAtEnd();
    }

    LogTrail {
        id: trail
        objectName: "logTrail"
        // Following, the newest row in view once the view has laid the rows out.
        onRowsInserted: Qt.callLater(pane.followEnd)
        onModelReset: Qt.callLater(pane.followEnd)
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 4
        spacing: 4

        RowLayout {
            spacing: 6
            Button {
                objectName: "trailLogs"
                text: qsTr("Trail the project's logs")
                enabled: !trail.trailing && pane.folder.length > 0
                onClicked: trail.start(pane.folder)
            }
            Button {
                objectName: "followButton"
                text: trail.following ? qsTr("Pause") : qsTr("Follow")
                onClicked: {
                    if (trail.following) {
                        trail.pause();
                    } else {
                        trail.resume();
                        list.positionViewAtEnd();
                    }
                }
            }
            Text {
                objectName: "unseen"
                text: trail.following || trail.unseen === 0 ? "" : qsTr("%1 new").arg(trail.unseen)
                textFormat: Text.PlainText
                color: "#FFC864"
            }
            Text {
                objectName: "counts"
                text: qsTr("%1 lines, %2 hidden").arg(trail.held).arg(trail.hidden) + (trail.left > 0 ? qsTr(", %1 older let go").arg(trail.left) : "")
                textFormat: Text.PlainText
                color: "#9A9AA3"
            }
            Text {
                objectName: "trailStatus"
                text: trail.status
                textFormat: Text.PlainText
                color: "#9A9AA3"
                elide: Text.ElideLeft
                Layout.fillWidth: true
            }
        }

        RowLayout {
            spacing: 6
            TextField {
                id: filterText
                objectName: "filterText"
                placeholderText: qsTr("Filter by text")
                Layout.fillWidth: true
                onTextChanged: pane.applyFilter()
            }
            CheckBox {
                id: caseBox
                objectName: "caseBox"
                text: qsTr("Case")
                onCheckedChanged: pane.applyFilter()
            }
            ComboBox {
                id: matchedBox
                objectName: "matchedBox"
                textRole: "label"
                valueRole: "value"
                model: [{ label: qsTr("All lines"), value: "all" }, { label: qsTr("Matched"), value: "matched" }, { label: qsTr("Unmatched"), value: "unmatched" }]
                    .concat(Array.from(trail.rules, (r) => ({ label: r, value: "rule:" + r })))
                onActivated: {
                    pane.matchedChoice = currentValue;
                    pane.applyFilter();
                }
                // A rule arriving rebuilds the list: the choice stays chosen.
                onModelChanged: Qt.callLater(() => currentIndex = Math.max(0, indexOfValue(pane.matchedChoice)))
            }
            ComboBox {
                id: sourceBox
                objectName: "sourceBox"
                textRole: "label"
                valueRole: "value"
                // Each log by its id as the instance names it, whatever characters it holds.
                model: [{ label: qsTr("All logs"), value: "" }].concat(Array.from(trail.sources, (s) => ({ label: s, value: s })))
                onActivated: {
                    pane.sourceChoice = currentValue;
                    pane.applyFilter();
                }
                onModelChanged: Qt.callLater(() => currentIndex = Math.max(0, indexOfValue(pane.sourceChoice)))
            }
            Button {
                objectName: "copyButton"
                text: qsTr("Copy")
                enabled: pane.anchorRow >= 0
                onClicked: pane.copyRows(false)
            }
            Button {
                objectName: "copyContextButton"
                text: qsTr("Copy with time and log")
                enabled: pane.anchorRow >= 0
                onClicked: pane.copyRows(true)
            }
        }

        ListView {
            id: list
            objectName: "trailList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: trail
            reuseItems: false
            // Scrolling away from the newest line stops following: once a person's drag or flick
            // has taken the view off the end (it starts at the end, so its start says nothing).
            // While every row fits in the pane the newest is always in view, whatever a flick's
            // bounce does: nothing to pause (C-255's twelfth refute round).
            onContentYChanged: if (moving && trail.following && contentHeight > height && !atYEnd) trail.pause()
            delegate: Rectangle {
                id: row
                required property int index
                required property string kind
                required property string source
                required property string arrival
                required property string text
                required property string rules
                // How the row's text is drawn, and what its other texts draw, for a test to read.
                readonly property int textFormat: rowText.textFormat
                readonly property string drawnTime: rowTime.text
                readonly property string drawnLog: rowLog.text
                readonly property string drawnRules: rowRules.text
                readonly property string drawnText: rowText.text
                // Whether the row's texts are drawn whole: the line's not cut, over how many lines;
                // the log's, the line's and the rules' each within its own width and the row's,
                // and the row as tall as the tallest; and the share of the row the line has.
                readonly property bool truncated: rowText.truncated
                readonly property int drawnLines: rowText.lineCount
                readonly property int rulesLines: rowRules.lineCount
                readonly property int logLines: rowLog.lineCount
                readonly property bool logTruncated: rowLog.truncated
                readonly property real textShare: rowText.width / width
                readonly property bool fits: [rowTime, rowLog, rowText, rowRules].every((t) => t.contentWidth <= t.width + 0.5 && t.x + t.width <= width + 0.5 && height + 0.5 >= t.contentHeight)
                objectName: "trailRow" + index
                width: list.width
                // A line wider than the pane wraps onto the lines below, and so do a long log id and
                // many rules within their share of the row: every character is drawn.
                height: Math.max(20, rowText.implicitHeight, rowLog.implicitHeight, rowRules.implicitHeight)
                readonly property bool selected: pane.anchorRow >= 0 && index >= Math.min(pane.anchorRow, pane.currentRow < 0 ? pane.anchorRow : pane.currentRow) && index <= Math.max(pane.anchorRow, pane.currentRow < 0 ? pane.anchorRow : pane.currentRow)
                color: selected ? "#2B2838" : "transparent"
                RowLayout {
                    anchors.fill: parent
                    spacing: 8
                    Text {
                        id: rowTime
                        Layout.alignment: Qt.AlignTop
                        // The arrival's time of day, UTC, to the millisecond.
                        text: row.arrival.length > 11 ? row.arrival.substring(11, 23) : ""
                        textFormat: Text.PlainText
                        color: "#7F8088"
                        font.family: "monospace"
                    }
                    Text {
                        id: rowLog
                        Layout.alignment: Qt.AlignTop
                        // At most a sixth of the row, wrapped onto lines below past it.
                        Layout.maximumWidth: row.width / 6
                        text: row.source
                        textFormat: Text.PlainText
                        color: "#9A9AA3"
                        font.family: "monospace"
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                    }
                    Text {
                        id: rowText
                        // A line is the plant's text, drawn as its characters (the review's entry 34),
                        // wrapped at a space or, for a word wider than the pane, anywhere.
                        text: row.text
                        textFormat: Text.PlainText
                        color: row.kind === "gap" ? "#FF8F8F" : (row.rules.length > 0 ? "#E8E8EC" : "#B0B0B8")
                        font.family: "monospace"
                        font.italic: row.kind === "gap"
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignTop
                    }
                    Text {
                        id: rowRules
                        Layout.alignment: Qt.AlignTop
                        // At most a quarter of the row, wrapped onto lines below past it: the line
                        // keeps the rest (C-255's eleventh refute round).
                        Layout.maximumWidth: row.width / 4
                        text: row.rules
                        textFormat: Text.PlainText
                        color: "#8FB8FF"
                        font.family: "monospace"
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                    }
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: (mouse) => {
                        if ((mouse.modifiers & Qt.ShiftModifier) && pane.anchorRow >= 0)
                            pane.select(pane.anchorRow, row.index);
                        else
                            pane.select(row.index, row.index);
                    }
                }
            }
        }
    }
}
