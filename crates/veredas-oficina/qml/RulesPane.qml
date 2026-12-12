// The Rules pane (C-263): a capture rule of the project, or one typed, judged by portal's project
// reader and tried live against the trail's newest lines or lines typed; nothing is written.
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Oficina

Rectangle {
    id: pane
    color: "#121214"
    // The check boxes' and labels' words light on the pane's dark ground (fields keep their own).
    palette.windowText: "#D8D8DE"

    // The project folder whose rules are tried (the tree's).
    property string folder: ""
    // The logs pane's trail, whose newest lines are tried.
    property var trail: null
    // The rule's scope and key as they stand ("": every log, no key), and each group's type's word
    // as the rule holds it (a group not named: text).
    property string scope: ""
    property string key: ""
    property var types: ({})
    // Whether the trail's lines are tried; else the lines typed.
    property bool fromTrail: true
    readonly property var kinds: ["text", "int", "float", "time"]

    RuleTester {
        id: tester
        objectName: "ruleTester"
    }

    // The rule as it stands judged by portal, then tried on the lines held.
    function compile() {
        tester.compile(nameField.text, patternField.text, pane.scope, pane.key, JSON.stringify(pane.types));
    }
    // The lines taken again: the trail's newest, or the lines typed as the picked log's.
    function feed() {
        if (pane.fromTrail) {
            if (pane.trail)
                tester.tryTrail(pane.trail.newest(200));
        } else {
            tester.tryTyped(linesField.text, typedLog.currentIndex >= 0 ? tester.logs[typedLog.currentIndex] : "");
        }
    }
    // The project's rules read again, as a person clicks "Read the rules".
    function readRules() {
        tester.read(pane.folder);
        rulePick.currentIndex = -1;
        pane.feed();
    }
    // A rule of the project picked, as a person picks it: its fields as the file writes them,
    // judged and tried.
    function pickRule(i) {
        rulePick.currentIndex = i;
        const r = JSON.parse(tester.ruleAt(i));
        nameField.text = r.name;
        patternField.text = r.pattern;
        pane.scope = r.scope;
        pane.key = r.key;
        pane.types = r.types;
        pane.compile();
    }
    // A rule begun anew: every field empty.
    function newRule() {
        rulePick.currentIndex = -1;
        nameField.text = "";
        patternField.text = "";
        pane.scope = "";
        pane.key = "";
        pane.types = ({});
        pane.compile();
    }
    // A group's type, the scope and the key, as a person picks them.
    function setType(group, kind) {
        const t = Object.assign({}, pane.types);
        t[group] = kind;
        pane.types = t;
        pane.compile();
    }
    function setScope(log) {
        pane.scope = log;
        pane.compile();
    }
    function setKey(group) {
        pane.key = group;
        pane.compile();
    }
    // The trail's lines tried, or the lines typed as lines of the log at `i`.
    function useTrail() {
        pane.fromTrail = true;
        pane.feed();
    }
    function useTyped(i) {
        typedLog.currentIndex = i;
        pane.fromTrail = false;
        pane.feed();
    }
    function typeOf(group) {
        const t = pane.types[group];
        return t === undefined || t === "" ? "text" : t;
    }

    // What the tester holds, for a test to read (the tester is no item): the outcome as JSON, and
    // the rules, the logs and the pattern's groups.
    readonly property string outcome: tester.outcome
    function listsJson() {
        return JSON.stringify({ rules: Array.from(tester.rules), logs: Array.from(tester.logs), groups: Array.from(tester.groups) });
    }

    // The rows as drawn, for a test to read: set by `describeRows`.
    property string drawnJson: ""
    function describeRows() {
        const out = [];
        for (let i = 0; i < outcomeList.count; i++) {
            const item = outcomeList.itemAtIndex(i);
            if (item)
                out.push(item.drawn());
        }
        drawnJson = JSON.stringify(out);
    }

    // Tried again as lines arrive, while the trail's lines are the ones tried.
    Connections {
        target: pane.trail
        enabled: pane.fromTrail
        function onReceivedChanged() {
            pane.feed();
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 4
        spacing: 4

        RowLayout {
            spacing: 6
            Button {
                objectName: "readRules"
                text: qsTr("Read the rules")
                enabled: pane.folder.length > 0
                onClicked: pane.readRules()
            }
            ComboBox {
                id: rulePick
                objectName: "rulePick"
                Layout.preferredWidth: 220
                model: tester.rules
                enabled: tester.rules.length > 0
                onActivated: (i) => pane.pickRule(i)
            }
            Button {
                objectName: "newRule"
                text: qsTr("A new rule")
                enabled: pane.folder.length > 0
                onClicked: pane.newRule()
            }
            Text {
                objectName: "rulesStatus"
                Layout.fillWidth: true
                text: tester.status
                textFormat: Text.PlainText
                color: "#B0B0B8"
                elide: Text.ElideRight
            }
        }

        RowLayout {
            spacing: 6
            Text {
                text: qsTr("Name")
                color: "#B0B0B8"
            }
            TextField {
                id: nameField
                objectName: "ruleName"
                Layout.preferredWidth: 180
                font.family: "monospace"
                onTextEdited: pane.compile()
            }
            Text {
                text: qsTr("Scope")
                color: "#B0B0B8"
            }
            ComboBox {
                objectName: "ruleScope"
                Layout.preferredWidth: 180
                model: [qsTr("every log")].concat(Array.from(tester.logs))
                displayText: pane.scope === "" ? qsTr("every log") : pane.scope
                onActivated: (i) => pane.setScope(i === 0 ? "" : tester.logs[i - 1])
            }
            Text {
                text: qsTr("Key")
                color: "#B0B0B8"
            }
            ComboBox {
                objectName: "ruleKey"
                Layout.preferredWidth: 160
                model: [qsTr("no key")].concat(Array.from(tester.groups))
                displayText: pane.key === "" ? qsTr("no key") : pane.key
                onActivated: (i) => pane.setKey(i === 0 ? "" : tester.groups[i - 1])
            }
        }

        RowLayout {
            spacing: 6
            Text {
                text: qsTr("Pattern")
                color: "#B0B0B8"
            }
            TextField {
                id: patternField
                objectName: "rulePattern"
                Layout.fillWidth: true
                font.family: "monospace"
                placeholderText: qsTr("a regular expression with named groups: (?P<name>…)")
                onTextEdited: pane.compile()
            }
        }

        // Each value group's type, the key group apart.
        Flow {
            objectName: "ruleTypes"
            Layout.fillWidth: true
            spacing: 10
            Repeater {
                model: tester.groups
                Row {
                    id: typeRow
                    required property string modelData
                    visible: modelData !== pane.key
                    spacing: 4
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: typeRow.modelData
                        textFormat: Text.PlainText
                        color: "#D8D8DE"
                        font.family: "monospace"
                    }
                    ComboBox {
                        objectName: "ruleType_" + typeRow.modelData
                        width: 90
                        model: pane.kinds
                        displayText: pane.typeOf(typeRow.modelData)
                        onActivated: (i) => pane.setType(typeRow.modelData, pane.kinds[i])
                    }
                }
            }
        }

        // Portal's refusal of the rule, in its own line: nothing is tried while it stands.
        Text {
            objectName: "ruleRefusal"
            Layout.fillWidth: true
            visible: text.length > 0
            text: tester.refusal
            textFormat: Text.PlainText
            color: "#FF8F8F"
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }

        RowLayout {
            spacing: 6
            RadioButton {
                objectName: "fromTrail"
                text: qsTr("The trail's newest lines")
                checked: true
                onClicked: pane.useTrail()
            }
            RadioButton {
                objectName: "fromTyped"
                text: qsTr("Lines typed, as lines of")
                onClicked: pane.useTyped(Math.max(typedLog.currentIndex, 0))
            }
            ComboBox {
                id: typedLog
                objectName: "typedLog"
                Layout.preferredWidth: 180
                model: tester.logs
                onActivated: (i) => pane.useTyped(i)
            }
            Text {
                objectName: "ruleTotals"
                Layout.fillWidth: true
                text: tester.totals
                textFormat: Text.PlainText
                color: "#B0B0B8"
                elide: Text.ElideRight
            }
        }

        TextArea {
            id: linesField
            objectName: "typedLines"
            visible: !pane.fromTrail
            Layout.fillWidth: true
            Layout.preferredHeight: 72
            font.family: "monospace"
            placeholderText: qsTr("lines to try, one a line")
            onTextChanged: if (!pane.fromTrail) pane.feed()
        }

        // Each line tried, in its log's order: matched or not, its key and every value group.
        ListView {
            id: outcomeList
            objectName: "ruleOutcome"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: JSON.parse(tester.outcome.length > 0 ? tester.outcome : "[]")
            delegate: Column {
                id: row
                required property var modelData
                required property int index
                objectName: "ruleRow" + index
                width: outcomeList.width
                // What the row draws, in order, for a test to read.
                function drawn() {
                    const out = [verdictText.text, logText.text, stampText.text, lineText.text, keyText.text];
                    for (let i = 0; i < groupWords.count; i++)
                        out.push(groupWords.itemAt(i).text);
                    return out;
                }
                Row {
                    spacing: 8
                    Text {
                        id: verdictText
                        width: 90
                        text: row.modelData.verdict
                        textFormat: Text.PlainText
                        color: row.modelData.verdict === "matched" ? "#8FD88F" : "#7F8088"
                        font.family: "monospace"
                    }
                    Text {
                        id: logText
                        text: row.modelData.log
                        textFormat: Text.PlainText
                        color: "#B0B0B8"
                        font.family: "monospace"
                    }
                    Text {
                        id: stampText
                        text: row.modelData.stamp
                        textFormat: Text.PlainText
                        color: "#B0B0B8"
                        font.family: "monospace"
                    }
                    // A line from outside, drawn as its characters (entry 34).
                    Text {
                        id: lineText
                        text: row.modelData.line
                        textFormat: Text.PlainText
                        color: "#E8E8EC"
                        font.family: "monospace"
                    }
                }
                Row {
                    leftPadding: 98
                    spacing: 14
                    visible: row.modelData.verdict === "matched"
                    Text {
                        id: keyText
                        visible: text.length > 0
                        text: row.modelData.key
                        textFormat: Text.PlainText
                        color: "#8FB8FF"
                        font.family: "monospace"
                    }
                    Repeater {
                        id: groupWords
                        model: row.modelData.groups
                        Text {
                            required property var modelData
                            text: modelData[0]
                            textFormat: Text.PlainText
                            color: modelData[1] === "refused" ? "#FF8F8F" : modelData[1] === "absent" ? "#7F8088" : "#D8D8DE"
                            font.family: "monospace"
                        }
                    }
                }
            }
        }
    }
}
