// The Search pane (C-261): the project's logs searched where they lie by portal's search over logs
// at rest, the hits drawn as they are found, copied exactly or as grep prints them.
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Oficina

Rectangle {
    id: pane
    color: "#121214"
    // The check boxes' and labels' words light on the pane's dark ground (fields keep their own).
    palette.windowText: "#D8D8DE"

    // The project folder whose logs are searched (the tree's).
    property string folder: ""
    // The logs left out of the next search, by id: every log is searched unless a person unticks it.
    // An object without a prototype, read by its own keys alone, so that an id like `constructor`
    // or `__proto__` is a key like any other.
    property var leftOut: Object.create(null)
    function isLeftOut(id) {
        return Object.prototype.hasOwnProperty.call(pane.leftOut, id) && pane.leftOut[id] === true;
    }
    // What the last copy put on the clipboard, for a test to read.
    property string lastCopied: ""
    // The rows as drawn, for a test to read: set by `describe`.
    property string rowsJson: ""
    readonly property bool searching: search.searching
    readonly property int firstSelected: search.firstSelected
    readonly property int lastSelected: search.lastSelected
    // How many searches have ended, for a test to wait on.
    property int searchesEnded: 0
    // The row a selection began at: a shift-click selects from it.
    property int anchor: -1

    onFolderChanged: if (folder.length > 0) search.open(folder)

    function describe() {
        const out = [];
        for (let i = 0; i < list.count; i++) {
            const item = list.itemAtIndex(i);
            if (item)
                out.push([item.kind, item.drawnHead, item.drawnNumber, item.drawnText, item.textFormat]);
        }
        rowsJson = JSON.stringify(out);
    }

    // Every row of the model in order, drawn or not (the view draws those in sight): kind, file,
    // number, matching, pieces, characters more, why, a file's matches; for a test to read.
    property string allRowsJson: ""
    function describeAll() {
        const out = [];
        for (let i = 0; i < search.rowCount(); i++) {
            const ix = search.index(i, 0);
            const row = [];
            for (let role = 256; role <= 263; role++)
                row.push(search.data(ix, role));
            out.push(row);
        }
        allRowsJson = JSON.stringify(out);
    }

    // The search as the form stands: every log of the project but those left out.
    function start() {
        const leftOutIds = Object.keys(pane.leftOut).filter((id) => pane.isLeftOut(id));
        const patterns = [];
        const negated = [];
        for (let i = 0; i < patternRows.count; i++) {
            patterns.push(patternRows.get(i).text);
            negated.push(patternRows.get(i).negated ? "true" : "false");
        }
        return search.search(leftOutIds, patterns, negated, combineBox.currentValue, literalBox.checked, caseBox.checked, wordsBox.checked, beforeBox.value, afterBox.value, binaryBox.checked);
    }

    function select(first, last) {
        search.select(first, last);
    }

    function copyRows(asGrep) {
        if (firstSelected < 0)
            return;
        lastCopied = search.copy(asGrep);
    }

    function addPattern() {
        patternRows.append({ "text": "", "negated": false });
    }

    LogSearch {
        id: search
        objectName: "logSearch"
        onSearchingChanged: if (!searching) pane.searchesEnded++
    }

    ListModel {
        id: patternRows
        ListElement { text: ""; negated: false }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 4
        spacing: 4

        // The project's logs, each searched unless unticked.
        Flow {
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: search.logIds
                CheckBox {
                    required property int index
                    required property string modelData
                    objectName: "log" + index
                    text: search.logs[index] ?? modelData
                    checked: !pane.isLeftOut(modelData)
                    onToggled: {
                        const next = Object.assign(Object.create(null), pane.leftOut);
                        next[modelData] = !checked;
                        pane.leftOut = next;
                    }
                }
            }
        }

        // The patterns, each negatable.
        Repeater {
            model: patternRows
            RowLayout {
                id: patternRow
                required property int index
                required property string text
                required property bool negated
                Layout.fillWidth: true
                spacing: 6
                CheckBox {
                    objectName: "negate" + patternRow.index
                    text: qsTr("not")
                    checked: patternRow.negated
                    onToggled: patternRows.setProperty(patternRow.index, "negated", checked)
                }
                TextField {
                    objectName: "pattern" + patternRow.index
                    Layout.fillWidth: true
                    placeholderText: literalBox.checked ? qsTr("text") : qsTr("regular expression")
                    text: patternRow.text
                    font.family: "monospace"
                    onTextEdited: patternRows.setProperty(patternRow.index, "text", text)
                    onAccepted: pane.start()
                }
                Button {
                    objectName: "removePattern" + patternRow.index
                    text: qsTr("Remove")
                    enabled: patternRows.count > 1
                    onClicked: patternRows.remove(patternRow.index)
                }
            }
        }

        RowLayout {
            spacing: 6
            Button {
                objectName: "addPattern"
                text: qsTr("Add a pattern")
                onClicked: pane.addPattern()
            }
            ComboBox {
                id: combineBox
                objectName: "combine"
                implicitContentWidthPolicy: ComboBox.WidestText
                textRole: "text"
                valueRole: "value"
                model: [
                    { "value": "every", "text": qsTr("every pattern holds") },
                    { "value": "any", "text": qsTr("any pattern holds") },
                    { "value": "odd", "text": qsTr("an odd number hold") }
                ]
            }
            CheckBox {
                id: literalBox
                objectName: "literal"
                text: qsTr("literal text")
            }
            CheckBox {
                id: caseBox
                objectName: "caseBox"
                text: qsTr("match case")
            }
            CheckBox {
                id: wordsBox
                objectName: "wordsBox"
                text: qsTr("whole words")
            }
            CheckBox {
                id: binaryBox
                objectName: "binaryBox"
                text: qsTr("binary files too")
            }
            Label {
                text: qsTr("context")
                color: "#B0B0B8"
            }
            SpinBox {
                id: beforeBox
                objectName: "before"
                from: 0
                to: 20
            }
            SpinBox {
                id: afterBox
                objectName: "after"
                from: 0
                to: 20
            }
        }

        RowLayout {
            spacing: 6
            Button {
                objectName: "searchButton"
                text: qsTr("Search")
                // A project refused or naming no log is read again at each click.
                enabled: pane.folder.length > 0
                onClicked: pane.start()
            }
            Button {
                objectName: "stopButton"
                text: qsTr("Stop")
                enabled: search.searching
                onClicked: search.stop()
            }
            Button {
                objectName: "copyExact"
                text: qsTr("Copy")
                enabled: pane.firstSelected >= 0
                onClicked: pane.copyRows(false)
            }
            Button {
                objectName: "copyGrep"
                text: qsTr("Copy as grep prints")
                enabled: pane.firstSelected >= 0
                onClicked: pane.copyRows(true)
            }
            Text {
                objectName: "searchStatus"
                Layout.fillWidth: true
                text: search.status
                textFormat: Text.PlainText
                color: "#B0B0B8"
                elide: Text.ElideRight
            }
        }

        // Why the last Search was refused, or the project could not be read: its own line, which a
        // search running does not write over; gone when a search starts.
        Text {
            objectName: "searchRefusal"
            Layout.fillWidth: true
            visible: text.length > 0
            text: search.refusal
            textFormat: Text.PlainText
            color: "#FF8F8F"
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }

        ListView {
            id: list
            objectName: "searchList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: search
            reuseItems: false
            delegate: Rectangle {
                id: row
                required property int index
                required property string kind
                required property string file
                required property string number
                required property bool matching
                required property string pieces
                required property int more
                required property string why
                required property int matches
                required property string html
                // What the row draws, for a test to read: a head's, a break's or an unread row's
                // words, a line's number and its text as drawn, and how.
                readonly property string drawnHead: head.text
                readonly property string drawnNumber: rowNumber.text
                readonly property string drawnText: rowText.text
                readonly property int textFormat: rowText.textFormat
                objectName: "searchRow" + index
                width: list.width
                height: Math.max(20, kind === "line" ? Math.max(rowNumber.implicitHeight, rowText.implicitHeight) : head.implicitHeight)
                readonly property bool selected: pane.firstSelected >= 0 && index >= pane.firstSelected && index <= pane.lastSelected
                color: selected ? "#2B2838" : "transparent"
                // A file's head, a break, or a file that could not be read.
                Text {
                    id: head
                    visible: row.kind !== "line"
                    width: parent.width
                    text: row.kind === "file" ? (row.matches >= 0 ? row.file + ": " + row.matches + (row.matches === 1 ? qsTr(" matching line") : qsTr(" matching lines")) : row.file)
                        : row.kind === "break" ? "--"
                        : row.kind === "unread" ? qsTr("%1: %2").arg(row.file).arg(row.why) : ""
                    textFormat: Text.PlainText
                    color: row.kind === "unread" ? "#FF8F8F" : row.kind === "file" ? "#8FB8FF" : "#7F8088"
                    font.family: "monospace"
                    font.bold: row.kind === "file"
                    wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                }
                RowLayout {
                    visible: row.kind === "line"
                    anchors.fill: parent
                    spacing: 8
                    Text {
                        id: rowNumber
                        Layout.alignment: Qt.AlignTop
                        Layout.preferredWidth: 64
                        horizontalAlignment: Text.AlignRight
                        text: row.number + (row.matching ? ":" : "-")
                        textFormat: Text.PlainText
                        color: "#7F8088"
                        font.family: "monospace"
                    }
                    Text {
                        id: rowText
                        objectName: "searchText" + row.index
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignTop
                        // The line's characters escaped, its matches marked (the model's `html`).
                        text: row.kind === "line" ? row.html + (row.more > 0 ? " … " + row.more + (row.more === 1 ? qsTr(" more character") : qsTr(" more characters")) : "") : ""
                        textFormat: Text.RichText
                        color: row.matching ? "#E8E8EC" : "#9A9AA3"
                        font.family: "monospace"
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                    }
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: (mouse) => {
                        if ((mouse.modifiers & Qt.ShiftModifier) && pane.anchor >= 0 && pane.firstSelected >= 0) {
                            pane.select(pane.anchor, row.index);
                        } else {
                            pane.anchor = row.index;
                            pane.select(row.index, row.index);
                        }
                    }
                }
            }
        }
    }
}
