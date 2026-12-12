// Oficina's window: the workbench, its panes docked by KDDockWidgets. The project pane first, an
// editor for each file opened from it (C-253), the logs (C-255), the session (C-254), the runs
// (C-257) and supervisão's host (C-256) across the bottom, a supervisão page opened as a tab where
// the editors open; the inspector and the rest arrive with their clauses (docs/oficina-plan.md).
import QtQuick
import QtQuick.Controls
import com.kdab.dockwidgets 2.0 as KDDW

ApplicationWindow {
    id: window
    objectName: "oficina"
    visible: true
    width: 1280
    height: 800
    title: "Oficina"
    color: "#141416"

    // The platform Qt runs the window on (C-252), for a test to read.
    readonly property string platform: Qt.platform.pluginName

    // What draws the window, as its start found it (C-256), for a test to read: `software: <why>`
    // (the web view then started without the GPU) or `GPU: <the adapter>`.
    property string drawing: ""

    // What the window has to say that belongs to no pane: why it did not close.
    property string message: ""

    // A window holding unsaved editors does not close: each is saved or reopened from the disk
    // first, so nothing typed is lost by closing the window. Asked by the window's close guard
    // (cpp/shell.cpp) before the docks are touched.
    function mayClose() {
        const unsaved = area.editors.filter((d) => d.editor.modified).map((d) => d.editor.path);
        if (unsaved.length > 0) {
            message = qsTr("Not closed: %1 unsaved. Save each, or reopen it from the disk.").arg(unsaved.join(", "));
            return false;
        }
        return true;
    }

    Text {
        id: status
        objectName: "status"
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 4 }
        height: window.message.length > 0 ? 22 : 0
        text: window.message
        textFormat: Text.PlainText
        color: "#FFC864"
        elide: Text.ElideRight
    }

    // An editor's dock: closable only while its file holds nothing unsaved.
    Component {
        id: editorDock
        KDDW.DockWidget {
            id: dock
            property string file
            readonly property alias editor: pane
            title: pane.title
            options: pane.modified ? KDDW.KDDockWidgets.DockWidgetOption_NotClosable : KDDW.KDDockWidgets.DockWidgetOption_None
            EditorPane {
                id: pane
                anchors.fill: parent
            }
        }
    }

    // A supervisão session's page (C-256): a tab where the editors open.
    Component {
        id: pageDock
        KDDW.DockWidget {
            property string session
            readonly property alias page: pane
            PagePane {
                id: pane
                anchors.fill: parent
            }
        }
    }

    KDDW.DockingArea {
        id: area
        objectName: "area"
        anchors { left: parent.left; right: parent.right; top: parent.top; bottom: status.top }
        uniqueName: "workbench"

        // The editors' docks, in the order their files were first opened; a closed one is kept,
        // and opened again for its file.
        property var editors: []
        property int opened: 0
        // The supervisão pages' docks, one per session opened; closed with their host.
        property var pages: []

        // The docks as they stand, for a test to read (the tests' driver reaches items, not the
        // docks themselves): each dock's name, open, floating, whether its pane sits inside this
        // docking area (its parents reach it) and is drawn in this window, set by `describeDocks`.
        property string docks: ""

        function inside(item, ancestor) {
            for (let p = item; p; p = p.parent) {
                if (p === ancestor)
                    return true;
            }
            return false;
        }

        // What a person does with a dock's title bar and the window's menu: close it, open it.
        function closeDock(name) {
            return dockNamed(name).close();
        }

        function openDock(name) {
            dockNamed(name).open();
        }

        // A dock's close button, as its title bar draws it (the group's, for docks tabbed
        // together): whether it is enabled, and what pressing it does.
        function closeButtonEnabled(name) {
            return dockNamed(name).actualTitleBar.closeButtonEnabled;
        }

        function pressClose(name) {
            dockNamed(name).actualTitleBar.onCloseClicked();
        }

        // Whether a dock is open, for a test to read.
        function describeOpen(name) {
            const d = dockNamed(name);
            return d ? d.isOpen : false;
        }

        // A dock's title as its title bar draws it (the current tab's, for docks tabbed together).
        function dockTitle(name) {
            return dockNamed(name).actualTitleBar.title;
        }

        // Where a dock's pane is drawn in the window, for a test to read: left, top, width, height.
        function paneRect(name) {
            const pane = name === "project" ? projectPane : name === "logs" ? trailPane : name === "session" ? sessionPane : name === "runs" ? runsPane : name === "pages" ? pagesPane : name === "search" ? searchPane : name === "store" ? storePane : name === "rules" ? rulesPane : name.startsWith("page_") ? dockNamed(name).page : dockNamed(name).editor;
            const at = pane.mapToItem(null, 0, 0);
            return JSON.stringify([at.x, at.y, pane.width, pane.height]);
        }

        function dockNamed(name) {
            return [projectDock, logsDock, sessionDock, runsDock, pagesDock, searchDock, storeDock, rulesDock].concat(editors, pages).find((d) => d.uniqueName === name);
        }

        // Where the logs dock sits, for a test to read: open, floating, its pane inside this
        // docking area, its pane's top and the project pane's bottom in the window, its pane's
        // width and the window's.
        function logsDockPlace() {
            const top = trailPane.mapToItem(null, 0, 0).y;
            const projectBottom = projectPane.mapToItem(null, 0, projectPane.height).y;
            return JSON.stringify([logsDock.isOpen, logsDock.isFloating, inside(trailPane, area), top, projectBottom, trailPane.width, window.width]);
        }

        function describeDocks() {
            const all = [[projectDock, projectPane]].concat(editors.map((d) => [d, d.editor]));
            docks = JSON.stringify(all.map(([dock, pane]) => [dock.uniqueName, dock.isOpen, dock.isFloating, inside(pane, area), pane.Window.window === window]));
        }

        // A file picked in the tree: its editor, made the first time (a tab beside the other
        // editors, or to the right of the project, above the logs, which keep the window's
        // width), opened again and brought forward after.
        function openEditor(path) {
            let dock = editors.find((d) => d.file === path);
            if (dock) {
                if (!dock.isOpen) {
                    dock.editor.refreshIfClean();
                    openDock(dock.uniqueName);
                }
                dock.setAsCurrentTab();
                return;
            }
            const n = opened;
            opened = n + 1;
            dock = editorDock.createObject(area, { uniqueName: "editor" + n, file: path });
            dock.editor.objectName = "editor" + n;
            dock.editor.load(path);
            const beside = editors.find((d) => d.isOpen);
            if (beside)
                beside.addDockWidgetAsTab(dock);
            else
                addDockWidget(dock, KDDW.KDDockWidgets.Location_OnRight, projectDock.isOpen ? projectDock : null, Qt.size(900, 800));
            editors = editors.concat([dock]);
            dock.setAsCurrentTab();
        }

        // A session's page, opened the first time as a tab beside an open editor or page (or to the
        // right of the project), opened again and brought forward after, at `url`.
        function openPage(name, title, url) {
            let dock = pages.find((d) => d.session === name);
            if (!dock) {
                dock = pageDock.createObject(area, { uniqueName: "page_" + name, session: name });
                dock.page.objectName = "page_" + name;
                const beside = editors.concat(pages).find((d) => d.isOpen);
                if (beside)
                    beside.addDockWidgetAsTab(dock);
                else
                    addDockWidget(dock, KDDW.KDDockWidgets.Location_OnRight, projectDock.isOpen ? projectDock : null, Qt.size(900, 800));
                pages = pages.concat([dock]);
            } else if (!dock.isOpen) {
                openDock(dock.uniqueName);
            }
            // Its tab named by the session's name (a lowercase name, its page's path), its title
            // shown in the Pages pane as plain text.
            dock.title = name;
            dock.page.url = url;
            dock.setAsCurrentTab();
        }

        // The host stopped or ended (or one found serving is left for another start): its pages'
        // tabs close.
        function closePages() {
            for (const d of pages) {
                if (d.isOpen)
                    d.close();
            }
        }

        KDDW.DockWidget {
            id: projectDock
            uniqueName: "project"
            title: qsTr("Project")
            ProjectPane {
                id: projectPane
                objectName: "projectPane"
                anchors.fill: parent
                onOpenFile: (path) => area.openEditor(path)
            }
        }

        // The project's logs as they arrive (C-255), across the bottom.
        KDDW.DockWidget {
            id: logsDock
            uniqueName: "logs"
            title: qsTr("Logs")
            TrailPane {
                id: trailPane
                objectName: "trailPane"
                anchors.fill: parent
                folder: projectPane.folder
            }
        }

        // The project's portal instance started or joined, left and watched (C-254): a tab beside
        // the logs, which stay in front.
        KDDW.DockWidget {
            id: sessionDock
            uniqueName: "session"
            title: qsTr("Session")
            SessionPane {
                id: sessionPane
                objectName: "sessionPane"
                anchors.fill: parent
                folder: projectPane.folder
            }
        }

        // A test of the project run and its record kept (C-257): a tab beside the logs and the
        // session.
        KDDW.DockWidget {
            id: runsDock
            uniqueName: "runs"
            title: qsTr("Runs")
            RunsPane {
                id: runsPane
                objectName: "runsPane"
                anchors.fill: parent
                folder: projectPane.folder
            }
        }

        // Supervisão's host started on a supervisão file of the project, its sessions' pages opened
        // from it (C-256): a tab beside the logs, the session and the runs.
        KDDW.DockWidget {
            id: pagesDock
            uniqueName: "pages"
            title: qsTr("Pages")
            PagesPane {
                id: pagesPane
                objectName: "pagesPane"
                anchors.fill: parent
                folder: projectPane.folder
                onOpenPage: (name, title, url) => area.openPage(name, title, url)
                onPhaseChanged: if (phase !== "serving" && phase !== "found") area.closePages()
            }
        }

        // The project's logs searched where they lie (C-261): a tab beside the logs, the session,
        // the runs and the pages.
        KDDW.DockWidget {
            id: searchDock
            uniqueName: "search"
            title: qsTr("Search")
            SearchPane {
                id: searchPane
                objectName: "searchPane"
                anchors.fill: parent
                folder: projectPane.folder
            }
        }

        function showPages() {
            pagesDock.setAsCurrentTab();
        }

        function showSearch() {
            searchDock.setAsCurrentTab();
        }

        // The project's store read through its portal instance (C-262): a tab beside the search.
        KDDW.DockWidget {
            id: storeDock
            uniqueName: "store"
            title: qsTr("Store")
            StorePane {
                id: storePane
                objectName: "storePane"
                anchors.fill: parent
                folder: projectPane.folder
            }
        }

        function showStore() {
            storeDock.setAsCurrentTab();
        }

        // A capture rule of the project, or one typed, tried on the trail's lines or lines typed
        // (C-263): a tab beside the store.
        KDDW.DockWidget {
            id: rulesDock
            uniqueName: "rules"
            title: qsTr("Rules")
            RulesPane {
                id: rulesPane
                objectName: "rulesPane"
                anchors.fill: parent
                folder: projectPane.folder
                trail: trailPane.logTrail
            }
        }

        function showRules() {
            rulesDock.setAsCurrentTab();
        }

        // The session dock brought forward, as a person clicks its tab.
        function showSession() {
            sessionDock.setAsCurrentTab();
        }

        function showRuns() {
            runsDock.setAsCurrentTab();
        }

        function showLogs() {
            logsDock.setAsCurrentTab();
        }

        // The bottom area 261 high: the logs pane keeps the 208 it had alone (240), the tab bar the
        // session's tab brings taking 21.
        Component.onCompleted: {
            addDockWidget(projectDock, KDDW.KDDockWidgets.Location_OnLeft, null, Qt.size(320, 800));
            addDockWidget(logsDock, KDDW.KDDockWidgets.Location_OnBottom, null, Qt.size(1280, 261));
            logsDock.addDockWidgetAsTab(sessionDock);
            logsDock.addDockWidgetAsTab(runsDock);
            logsDock.addDockWidgetAsTab(pagesDock);
            logsDock.addDockWidgetAsTab(searchDock);
            logsDock.addDockWidgetAsTab(storeDock);
            logsDock.addDockWidgetAsTab(rulesDock);
            logsDock.setAsCurrentTab();
        }
    }
}
