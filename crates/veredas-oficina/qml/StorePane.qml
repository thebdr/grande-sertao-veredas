// The Store pane (C-262): the project's store read through portal's client, its tables and views
// listed and paged, one SELECT run, and what the grid shows exported as CSV.
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Oficina

Rectangle {
    id: pane
    color: "#121214"
    // The check boxes' and labels' words light on the pane's dark ground (fields keep their own).
    palette.windowText: "#D8D8DE"

    // The project folder whose instance's store is read (the tree's).
    property string folder: ""
    // How many answers have come (a page shown or refused), for a test to wait on.
    property int answers: 0
    // The width of a column of the grid.
    readonly property int cellWidth: 160

    StoreExplorer {
        id: store
        objectName: "storeExplorer"
        onBusyChanged: if (!busy) pane.answers++
    }

    // Every row of the grid, drawn or not, as JSON (its cells as drawn and which are null), for a
    // test to read.
    property string rowsJson: ""
    function describeAll() {
        const out = [];
        for (let i = 0; i < store.rowCount(); i++) {
            const ix = store.index(i, 0);
            out.push([JSON.parse(store.data(ix, 256)), JSON.parse(store.data(ix, 257))]);
        }
        rowsJson = JSON.stringify(out);
    }

    // Where the export goes, asked as a person saves a file.
    FileDialog {
        id: exportDialog
        title: qsTr("Export as CSV")
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("CSV files (*.csv)")]
        defaultSuffix: "csv"
        onAccepted: store.exportTo(selectedFile)
    }
    // The list and the columns as JSON, for a test to read.
    function tablesJson() {
        return JSON.stringify(store.tables);
    }
    function columnsJson() {
        return JSON.stringify(store.columns);
    }
    // A table picked from the list, as a person picks it: shown from its first page.
    function pickTable(i) {
        tablePick.currentIndex = i;
        store.showTable(store.tableNames[i]);
    }
    // For a test: the export to a file named by its URL, as the dialog's answer gives it.
    function exportAt(url) {
        return store.exportTo(url);
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 4
        spacing: 4

        RowLayout {
            spacing: 6
            Button {
                objectName: "readStore"
                text: qsTr("Read the store")
                enabled: pane.folder.length > 0 && !store.busy
                onClicked: store.read(pane.folder)
            }
            ComboBox {
                id: tablePick
                objectName: "tablePick"
                Layout.preferredWidth: 320
                model: store.tables
                enabled: store.tableNames.length > 0
                onActivated: (i) => store.showTable(store.tableNames[i])
            }
            Text {
                objectName: "storeStatus"
                Layout.fillWidth: true
                text: store.status
                textFormat: Text.PlainText
                color: "#B0B0B8"
                elide: Text.ElideRight
            }
        }

        RowLayout {
            spacing: 6
            TextField {
                id: queryText
                objectName: "queryText"
                Layout.fillWidth: true
                placeholderText: qsTr("SELECT … (one query, read only)")
                font.family: "monospace"
                onAccepted: store.runQuery(text)
            }
            Button {
                objectName: "runQuery"
                text: qsTr("Run")
                enabled: queryText.text.length > 0 && pane.folder.length > 0
                onClicked: store.runQuery(queryText.text)
            }
        }

        // Portal's refusal of the last query or page, in its own line.
        Text {
            objectName: "storeRefusal"
            Layout.fillWidth: true
            visible: text.length > 0
            text: store.refusal
            textFormat: Text.PlainText
            color: "#FF8F8F"
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }

        RowLayout {
            spacing: 6
            Button {
                objectName: "previousPage"
                text: qsTr("Previous")
                enabled: store.hasPrevious && !store.busy
                onClicked: store.previous()
            }
            Button {
                objectName: "nextPage"
                text: qsTr("Next")
                enabled: store.hasNext && !store.busy
                onClicked: store.next()
            }
            Button {
                objectName: "exportCsv"
                text: qsTr("Export as CSV…")
                enabled: store.shown.length > 0 && !store.exporting
                onClicked: exportDialog.open()
            }
            Text {
                objectName: "pageSaid"
                text: store.shown.length > 0 ? store.shown + ": " + store.pageSaid : ""
                textFormat: Text.PlainText
                color: "#B0B0B8"
            }
            Text {
                objectName: "exportStatus"
                Layout.fillWidth: true
                text: store.exported
                textFormat: Text.PlainText
                color: "#B0B0B8"
                elide: Text.ElideRight
            }
        }

        // The grid: the columns' names and types over the rows.
        Flickable {
            id: grid
            objectName: "storeGrid"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: Math.max(width, store.columns.length * pane.cellWidth)
            contentHeight: height
            flickableDirection: Flickable.HorizontalFlick
            Column {
                width: grid.contentWidth
                height: grid.height
                Row {
                    objectName: "storeHeader"
                    Repeater {
                        model: store.columns
                        Text {
                            required property int index
                            required property string modelData
                            objectName: "storeColumn" + index
                            width: pane.cellWidth
                            text: modelData
                            textFormat: Text.PlainText
                            color: "#8FB8FF"
                            font.family: "monospace"
                            font.bold: true
                            elide: Text.ElideRight
                        }
                    }
                }
                ListView {
                    id: list
                    objectName: "storeRows"
                    width: grid.contentWidth
                    height: grid.height - 20
                    clip: true
                    model: store
                    delegate: Row {
                        id: row
                        required property int index
                        required property string cells
                        required property string nulls
                        objectName: "storeRow" + index
                        readonly property var drawn: JSON.parse(cells)
                        readonly property var isNull: JSON.parse(nulls)
                        Repeater {
                            model: row.drawn.length
                            Text {
                                required property int index
                                objectName: "storeCell" + index
                                // Whether it draws as a null, for a test to read.
                                readonly property bool drawnNull: font.italic
                                width: pane.cellWidth
                                // A cell is text from outside, drawn as its characters (entry 34); a
                                // null drawn apart, in its own colour and slant.
                                text: row.drawn[index]
                                textFormat: Text.PlainText
                                color: row.isNull[index] ? "#7F8088" : "#E8E8EC"
                                font.italic: row.isNull[index]
                                font.family: "monospace"
                                elide: Text.ElideRight
                            }
                        }
                    }
                }
            }
        }
    }
}
