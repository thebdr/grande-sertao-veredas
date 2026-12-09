// The editor (C-253): one file of the project as text, and a TOML file as a form beside it, two
// views of one document. The text view is a native text editor, the plan's fallback where Chromium
// cannot draw; the form is the document's own values (a format's schema shapes it later, C-258).
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Oficina

Rectangle {
    id: pane
    color: "#1B1B1E"

    // What the dock shows and asks: the file's name, marked while the document holds what the disk
    // does not (a typed text that does not parse among it: the document holds it as typed).
    readonly property bool modified: doc.modified
    readonly property string title: doc.name + (modified ? " •" : "")
    readonly property string path: doc.path

    // The file at `path` read into the editor.
    function load(path) {
        return doc.open(path);
    }

    // Read the file again when its editor opens again, if nothing is unsaved.
    function refreshIfClean() {
        if (!doc.modified)
            reopen();
    }

    // The file read again from the disk, this document's changes dropped, and the text view shown
    // the document's text whatever it held.
    function reopen() {
        if (doc.reload())
            showDocument();
    }

    // The text view's text set to the document's, Qt's own characters with it: set through an
    // empty text, as a text the view reads the same (a space where Qt holds a no-break space) is
    // otherwise no change to Qt, which would keep its old characters (C-253's eighth refute
    // round); and no step of before is left to undo.
    function showDocument() {
        textView.syncing = true;
        textView.text = "";
        textView.text = doc.text;
        textView.syncing = false;
        doc.forgetSteps(textView);
    }

    // Where the text view draws the character at a UTF-16 offset of its text, for a test to read:
    // its x and y in the view, where the error marker is drawn too.
    function rectAt(offset) {
        const r = textView.positionToRectangle(offset);
        return JSON.stringify([r.x, r.y]);
    }

    // What an input method does at the caret as a person begins an accented letter: `text` shown as
    // a composition, then dropped, nothing written. For a test: the window's tests depend on no
    // input method of the machine's.
    function compose(text) {
        return doc.compose(textView, text);
    }

    // What an input method does as a person's composition is done: `text` committed at the caret.
    // For a test.
    function commit(text) {
        return doc.commit(textView, text, 0, 0);
    }

    // The same over the `length` characters from `start` (from the caret, before it when negative:
    // a correction of the word before the caret). For a test.
    function commitOver(text, start, length) {
        return doc.commit(textView, text, start, length);
    }

    // True while the text view hands its text to the document, so the document's answer is not
    // written back over what is being typed.
    property bool fromText: false

    EditorDocument {
        id: doc
        objectName: "document"
    }

    Connections {
        target: doc
        function onTextChanged() {
            // The view's text is the document's anew (a form edit, a file read).
            if (!pane.fromText)
                pane.showDocument();
        }
    }

    RowLayout {
        id: bar
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 4 }
        spacing: 8
        Text {
            objectName: "fileName"
            text: doc.path
            textFormat: Text.PlainText
            color: "#E8E8EC"
            elide: Text.ElideLeft
            Layout.fillWidth: true
        }
        Text {
            objectName: "stamp"
            text: doc.stamp
            textFormat: Text.PlainText
            color: "#9A9AA3"
        }
        Button {
            objectName: "save"
            text: qsTr("Save")
            enabled: doc.modified && !doc.stale
            onClicked: doc.save()
        }
        Button {
            objectName: "overwrite"
            text: qsTr("Overwrite")
            visible: doc.changedOnDisk
            enabled: !doc.stale
            onClicked: doc.overwrite()
        }
        Button {
            objectName: "reopen"
            text: qsTr("Reopen from disk")
            visible: doc.modified || doc.stale || doc.changedOnDisk
            onClicked: pane.reopen()
        }
    }

    Text {
        id: errorLine
        objectName: "editorError"
        anchors { left: parent.left; right: parent.right; top: bar.bottom; margins: 4 }
        text: doc.error
        textFormat: Text.PlainText
        color: "#FF8F8F"
        wrapMode: Text.Wrap
    }

    SplitView {
        anchors { left: parent.left; right: parent.right; top: errorLine.bottom; bottom: parent.bottom }
        orientation: Qt.Horizontal

        ListView {
            id: form
            objectName: "form"
            // A file that is not TOML has no form: the text view takes the pane.
            visible: doc.toml
            SplitView.preferredWidth: doc.toml ? pane.width / 2 : 0
            clip: true
            model: doc
            // While the text does not parse, the form shows the document's last state, untouched.
            enabled: !doc.stale
            opacity: doc.stale ? 0.5 : 1
            delegate: RowLayout {
                id: fieldRow
                required property int index
                required property string path
                required property string kind
                required property string value
                required property string comment
                required property bool stamp
                objectName: "fieldRow" + index
                width: form.width
                spacing: 6
                Text {
                    objectName: "key"
                    text: fieldRow.path
                    textFormat: Text.PlainText
                    color: "#7F8088"
                    font.family: "monospace"
                    Layout.preferredWidth: form.width * 0.4
                    elide: Text.ElideMiddle
                }
                TextField {
                    objectName: "field" + fieldRow.index
                    text: fieldRow.value
                    // The stamp names the file's reader: shown, never the form's to change.
                    readOnly: fieldRow.stamp
                    font.family: "monospace"
                    Layout.fillWidth: true
                    onEditingFinished: {
                        if (text !== fieldRow.value)
                            doc.setField(fieldRow.index, text);
                    }
                }
                Text {
                    objectName: "comment"
                    text: fieldRow.comment
                    textFormat: Text.PlainText
                    color: "#8A8A92"
                    Layout.preferredWidth: form.width * 0.2
                    elide: Text.ElideRight
                }
            }
        }

        ScrollView {
            // What a person clicks to type in the text: its visible part (the text view itself grows
            // with its text, its centre below the view for a long file).
            objectName: "textScroll"
            SplitView.fillWidth: true
            TextArea {
                id: textView
                objectName: "textView"
                property bool syncing: false
                textFormat: TextEdit.PlainText
                font.family: "monospace"
                wrapMode: TextEdit.NoWrap
                color: "#D4D4DA"
                // Where the text that does not parse fails, at its character.
                Rectangle {
                    objectName: "errorMarker"
                    readonly property int line: doc.errorLine
                    readonly property int column: doc.errorColumn
                    readonly property rect at: textView.positionToRectangle(Math.min(doc.errorOffset, textView.length))
                    visible: doc.stale
                    x: at.x
                    y: at.y
                    width: Math.max(at.width, 8)
                    height: at.height
                    color: "transparent"
                    border.color: "#FF6B6B"
                }
                // Where Qt makes each change of the text, set before `textChanged` (the document's
                // `watch`): the change goes to the document with its place, so a no-break space
                // typed over with a space, or one of two like line feeds removed, is that one.
                property int editAt: -1
                property int editRemoved: 0
                property int editAdded: 0
                // What the change was to the view's undo stack: a new step, an undo, a redo.
                property int editKind: 0
                property int editStep: 0
                // The characters the change wrote, as Qt holds them.
                property string editInserted: ""
                Component.onCompleted: doc.watch(textView)
                onTextChanged: {
                    if (!syncing) {
                        pane.fromText = true;
                        doc.editText(text, [editAt, editRemoved, editAdded, editKind, editStep], editInserted);
                        pane.fromText = false;
                    }
                    editAt = -1;
                }
            }
        }
    }
}
