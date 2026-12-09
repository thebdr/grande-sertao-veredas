// The session pane (C-254): the project's portal instance started or joined, left, and watched as
// a page: the instance and its members, the session's sources with their health, its counters.
// The window is one member of the instance, whichever pane joined (the logs pane reads through the
// same membership).
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Oficina

Rectangle {
    id: pane
    color: "#121214"

    // The project folder watched (the tree's).
    property string folder: ""
    onFolderChanged: if (folder.length > 0) session.watch(folder)
    Component.onCompleted: if (folder.length > 0) session.watch(folder)

    readonly property string phase: session.phase
    readonly property int refreshed: session.refreshed

    // The page as drawn, for a test to read: set by `describe`. The members, the sources (each
    // cell's text as drawn) and the counters (label and value as drawn).
    property string drawnJson: ""
    function describe() {
        const members = [];
        for (let i = 0; i < memberList.count; i++) {
            const item = memberList.itemAtIndex(i);
            if (item)
                members.push(item.drawn);
        }
        const sources = [];
        for (let i = 0; i < sourceList.count; i++) {
            const item = sourceList.itemAtIndex(i);
            if (item)
                sources.push(item.drawn);
        }
        const counters = [];
        for (let i = 0; i + 1 < counterRepeater.count; i += 2)
            counters.push([counterRepeater.itemAt(i).text, counterRepeater.itemAt(i + 1).text]);
        drawnJson = JSON.stringify({ members: members, sources: sources, counters: counters });
    }

    // What the Restart button does when pressed, for a test to press it in the moment before a
    // read withdraws the button (a save mid-edit just made).
    function pressRestart() {
        session.restart();
    }

    // A list model kept in place from a JSON array, so the view keeps its scroll as rows refresh.
    function sync(model, json) {
        const rows = JSON.parse(json);
        if (model.count !== rows.length) {
            model.clear();
            for (const r of rows)
                model.append(r);
            return;
        }
        for (let i = 0; i < rows.length; i++)
            model.set(i, rows[i]);
    }

    PortalSession {
        id: session
        objectName: "portalSession"
        onSourcesJsonChanged: pane.sync(sources, sourcesJson)
        onMembersJsonChanged: pane.sync(members, JSON.stringify(JSON.parse(membersJson).map((m) => ({ name: m[0], joined: m[1], arm: m[2] }))))
        onCountersJsonChanged: counters.rows = JSON.parse(countersJson)
    }

    ListModel { id: sources }
    ListModel { id: members }
    QtObject {
        id: counters
        property var rows: []
    }

    ScrollView {
        anchors.fill: parent
        anchors.margins: 4
        contentWidth: availableWidth

        ColumnLayout {
            width: pane.width - 8
            spacing: 6

            RowLayout {
                spacing: 6
                Button {
                    objectName: "sessionJoin"
                    text: session.phase === "none" ? qsTr("Start") : qsTr("Join")
                    visible: session.phase === "none" || session.phase === "runs"
                    enabled: session.project.length > 0
                    onClicked: session.join()
                }
                Button {
                    objectName: "sessionLeave"
                    text: session.phase === "waiting" ? qsTr("Stop waiting") : qsTr("Leave")
                    visible: session.phase === "joined" || session.phase === "waiting"
                    onClicked: session.leave()
                }
                Text {
                    objectName: "sessionStatus"
                    text: session.status
                    textFormat: Text.PlainText
                    color: "#E8E8EC"
                    elide: Text.ElideLeft
                    Layout.fillWidth: true
                }
            }

            Text {
                objectName: "sessionNote"
                text: session.note
                visible: text.length > 0
                textFormat: Text.PlainText
                color: "#FFC864"
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }

            // An instance running the project's files as they were before an edit: joined only by
            // a person's choice.
            RowLayout {
                visible: session.phase === "earlier"
                spacing: 6
                Button {
                    objectName: "joinAsItRuns"
                    text: qsTr("Join it as it runs")
                    onClicked: session.joinAsItRuns()
                }
                Button {
                    objectName: "waitUntilItEnds"
                    text: qsTr("Wait until it ends")
                    onClicked: session.waitUntilItEnds()
                }
            }

            // Joined to such an instance.
            RowLayout {
                visible: session.phase === "joined" && session.earlier
                spacing: 6
                Text {
                    objectName: "earlierNotice"
                    text: qsTr("It runs an earlier version of the project's files: a saved change takes effect when it restarts.")
                        + (session.alone ? "" : " " + qsTr("No restart while other members use it."))
                    textFormat: Text.PlainText
                    color: "#FFC864"
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                }
                Button {
                    objectName: "restart"
                    text: qsTr("Restart with the saved files")
                    visible: session.alone && session.loadable
                    onClicked: session.restart()
                }
            }

            Text {
                objectName: "sessionInstance"
                text: session.instance.length > 0 ? session.instance + ", " + session.writes : ""
                visible: text.length > 0
                textFormat: Text.PlainText
                color: "#9A9AA3"
            }

            // The instance's members.
            ListView {
                id: memberList
                objectName: "memberList"
                model: members
                interactive: false
                implicitHeight: contentHeight
                Layout.fillWidth: true
                delegate: Text {
                    required property string name
                    required property string joined
                    required property bool arm
                    readonly property var drawn: [name, joined, arm]
                    text: qsTr("member %1, joined %2").arg(name).arg(joined) + (arm ? qsTr(", holds the switch armed") : "")
                    textFormat: Text.PlainText
                    color: "#C8C8CE"
                }
            }

            Text {
                objectName: "sessionLine"
                text: session.session
                visible: text.length > 0
                textFormat: Text.PlainText
                color: "#E8E8EC"
            }

            // Each source with its health, as portal serves it.
            ListView {
                id: sourceList
                objectName: "sourceList"
                model: sources
                interactive: false
                implicitHeight: contentHeight
                Layout.fillWidth: true
                visible: count > 0
                header: RowLayout {
                    width: sourceList.width
                    spacing: 8
                    Repeater {
                        model: [qsTr("Source"), qsTr("Kind"), qsTr("State"), qsTr("Count"), qsTr("Last arrival"), qsTr("Last stamp"), qsTr("History")]
                        Text {
                            required property string modelData
                            text: modelData
                            textFormat: Text.PlainText
                            color: "#7F8088"
                            Layout.preferredWidth: sourceList.width / 7
                        }
                    }
                }
                delegate: RowLayout {
                    id: sourceRow
                    required property string source
                    required property string name
                    required property string kind
                    required property string health
                    required property string detail
                    required property string count
                    required property string arrival
                    required property string stamp
                    required property string history
                    readonly property var cells: [name === source ? source : name + " (" + source + ")", kind, detail.length > 0 ? health + ": " + detail : health, count, arrival, stamp, history]
                    readonly property var drawn: cells
                    width: sourceList.width
                    spacing: 8
                    Repeater {
                        model: sourceRow.cells
                        Text {
                            required property string modelData
                            text: modelData
                            textFormat: Text.PlainText
                            color: "#D4D4DA"
                            elide: Text.ElideRight
                            Layout.preferredWidth: sourceList.width / 7
                        }
                    }
                }
            }

            // The session's counters and the store's vitals.
            GridLayout {
                id: counterGrid
                objectName: "counterGrid"
                columns: 2
                columnSpacing: 12
                rowSpacing: 2
                Repeater {
                    id: counterRepeater
                    model: counters.rows.length * 2
                    Text {
                        required property int index
                        readonly property var row: counters.rows[Math.floor(index / 2)]
                        text: row ? row[index % 2] : ""
                        textFormat: Text.PlainText
                        color: index % 2 === 0 ? "#7F8088" : "#D4D4DA"
                    }
                }
            }
        }
    }
}
