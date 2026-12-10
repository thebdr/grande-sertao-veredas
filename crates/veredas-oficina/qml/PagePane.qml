// A session's page served by supervisão's host (C-256), shown as a top-level page (the pages refuse
// a frame). No web channel is offered: a page Oficina does not ship finds no bridge object (the
// review's entry 32). What the page holds is read through a hook on Oficina's side, in a world of its
// own, never through a script the page carries.
import QtQuick
import QtWebEngine

Rectangle {
    id: pane
    color: "#1B1B1E"

    // The page's address: the host's, the session's path, a view's fragment.
    property string url: ""
    // What the last hook read, for a test.
    property string probe: ""

    function answer(r) {
        pane.probe = (r === undefined || r === null) ? "" : (typeof r === "string" ? r : JSON.stringify(r));
    }

    // Oficina's hook, in a world of its own: the page's document is read, while the page's scripts
    // can neither see the hook nor stand in for what it reads with globals of theirs.
    function evaluate(script) {
        web.runJavaScript(script, WebEngineScript.ApplicationWorld, pane.answer);
    }

    // The same hook in the page's own world, where its scripts run and where a bridge object would
    // be injected: what the page itself would find.
    function evaluateInPage(script) {
        web.runJavaScript(script, WebEngineScript.MainWorld, pane.answer);
    }

    WebEngineView {
        id: web
        objectName: "web"
        anchors.fill: parent
        url: pane.url
    }
}
