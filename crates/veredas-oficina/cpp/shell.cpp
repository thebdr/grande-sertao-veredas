#include "veredas-oficina/cpp/shell.h"

#include <algorithm>
#include <memory>
#include <tuple>
#include <utility>
#include <string>
#include <vector>

#include <QClipboard>
#include <QEvent>
#include <QGuiApplication>
#include <QInputMethodEvent>
#include <QMetaObject>
#include <QTextCharFormat>
#include <QPoint>
#include <QQmlApplicationEngine>
#include <QQuickTextDocument>
#include <QTextCursor>
#include <QTextDocument>
#include <QVariant>

#include <kddockwidgets/Config.h>
#include <kddockwidgets/qtquick/Platform.h>

#ifdef OFICINA_DRIVER
#include <Spix/AnyRpcServer.h>
#include <Spix/QtQmlBot.h>
#endif

namespace {

// The window's close, asked of the window before KDDockWidgets sees it (C-253). KDDockWidgets
// filters the window's close event to close every dock, an unsaved editor's among them, before
// QML's own `onClosing` could refuse; this filter, installed after its own, runs first, and lets
// the close through only when the window's `mayClose()` says nothing unsaved stands in the way.
class CloseGuard : public QObject
{
public:
    explicit CloseGuard(QObject *window)
        : QObject(window)
        , m_window(window)
    {
    }

protected:
    bool eventFilter(QObject *watched, QEvent *ev) override
    {
        if (watched == m_window && ev->type() == QEvent::Close) {
            QVariant may;
            const bool asked = QMetaObject::invokeMethod(m_window, "mayClose", Q_RETURN_ARG(QVariant, may));
            if (asked && !may.toBool()) {
                ev->ignore();
                return true;
            }
        }
        return QObject::eventFilter(watched, ev);
    }

private:
    QObject *m_window;
};

// Marks the edit while it takes an input method's event (a composition, a commit), so its watcher
// tells an input method's report of the caret's whole line from a key's (C-253's ninth refute
// round): the event is handed to the edit here, inside the mark.
class ComposingMark : public QObject
{
public:
    using QObject::QObject;

protected:
    bool eventFilter(QObject *watched, QEvent *ev) override
    {
        if (ev->type() != QEvent::InputMethod || watched->property("oficinaComposing").toBool())
            return QObject::eventFilter(watched, ev);
        watched->setProperty("oficinaComposing", true);
        watched->event(ev);
        watched->setProperty("oficinaComposing", false);
        return true;
    }
};

// The characters of a text document from `from` to `to`, as Qt holds them: a no-break space and a
// line separator kept, a block's end as U+2029. The last block's end is no character of the text.
QString heldText(QTextDocument *doc, int from, int to)
{
    const int end = doc->characterCount() - 1;
    QTextCursor c(doc);
    c.setPosition(std::clamp(from, 0, end));
    c.setPosition(std::clamp(to, 0, end), QTextCursor::KeepAnchor);
    return c.selectedText();
}

} // namespace

void oficina_set_clipboard(const QString &text)
{
    QGuiApplication::clipboard()->setText(text);
}

bool oficina_watch_edits(QObject *edit)
{
    if (!edit)
        return false;
    auto *quick = qobject_cast<QQuickTextDocument *>(edit->property("textDocument").value<QObject *>());
    QTextDocument *doc = quick ? quick->textDocument() : nullptr;
    if (!doc)
        return false;
    // The text document reports the change before its `contentsChanged`, which the edit turns
    // into `textChanged`: the place is set when QML reads the text. Qt reports a layout's or a
    // format's change the same way (an input method's, on a click into the text: the caret's
    // whole block), so the report is narrowed to the characters it changed, against a copy of
    // the text kept here; one that changed none says an empty change at its place (C-253's third
    // refute round). Qt holds every line's end as one block's end, whatever ends the line in the
    // file: in an edit Qt recorded on its undo stack (its undo or redo steps moved: an input
    // method's report moves its revision, not its undo stack), a block's end in the range is never
    // taken as unchanged, so a line break typed over a line break is the one typed (the fourth
    // round).
    auto held = std::make_shared<QString>(heldText(doc, 0, doc->characterCount()));
    edit->installEventFilter(new ComposingMark(edit));
    // The undo stack's counts as last seen, kept on the edit, so that emptying the stack
    // (`oficina_forget_steps`) resets them with it.
    edit->setProperty("oficinaSteps", QPoint(doc->availableUndoSteps(), doc->availableRedoSteps()));
    QObject::connect(doc, &QTextDocument::contentsChange, edit, [edit, doc, held](int at, int removed, int added) {
        const QPoint seen = edit->property("oficinaSteps").toPoint();
        const std::pair<int, int> now(doc->availableUndoSteps(), doc->availableRedoSteps());
        const std::pair<int, int> was(seen.x(), seen.y());
        const bool recorded = now != was;
        edit->setProperty("oficinaSteps", QPoint(now.first, now.second));
        // What the change was to the undo stack, by its count of undo steps alone (when Qt reports
        // an undo's change, the undo steps have gone down and the redo steps not yet up): more, a
        // step begun (1, a redo among them), the top's number now; fewer, the top step undone
        // (-1), its number; as many, part of the step on top, or no step (0). The endings a step
        // took away go back when it is undone (C-253's sixth refute round).
        int kind = 0;
        int step = now.first;
        if (now.first > was.first) {
            kind = 1;
        } else if (now.first < was.first) {
            kind = -1;
            step = was.first;
        }
        edit->setProperty("editKind", kind);
        edit->setProperty("editStep", step);
        const int oldLen = int(held->size());
        const int newLen = doc->characterCount() - 1;
        // The range within the text: past its end is the last block's end, no character.
        const int from = std::clamp(at, 0, oldLen);
        const int oldTo = std::clamp(at + removed, from, oldLen);
        const int newTo = std::clamp(at + added, from, std::max(from, newLen));
        if (oldLen - (oldTo - from) + (newTo - from) != newLen) {
            // The copy no longer matches the report: kept anew, the place not said.
            *held = heldText(doc, 0, doc->characterCount());
            edit->setProperty("editInserted", QString());
            edit->setProperty("editAt", -1);
            return;
        }
        const QString before = held->mid(from, oldTo - from);
        const QString after = heldText(doc, from, newTo);
        // The narrowed change: from the first character that differs to the last, a block's end
        // taken as unchanged only where `endsAlike`.
        const auto narrow = [&before, &after](bool endsAlike) {
            const auto same = [endsAlike](QChar a, QChar b) { return a == b && (endsAlike || a != QChar::ParagraphSeparator); };
            int p = 0;
            while (p < before.size() && p < after.size() && same(before[p], after[p]))
                ++p;
            int s = 0;
            while (s < before.size() - p && s < after.size() - p && same(before[before.size() - 1 - s], after[after.size() - 1 - s]))
                ++s;
            return std::pair<int, int>(p, s);
        };
        // An input method's composition or commit makes Qt report the caret's whole line, its end
        // with it, from the line's start: in such a report, made while the edit takes the input
        // method's event, the line ends are taken as unchanged where they are alike, so a letter
        // committed leaves its line's ending; but not where nothing else changed, so a line break
        // committed over an empty line's is the one committed (C-253's eighth refute round). A
        // key's report keeps its block ends as typed, over whole lines too (Return over a line
        // selected from its start, the ninth round).
        const bool composing = edit->property("oficinaComposing").toBool();
        const bool wholeLines = composing && !before.isEmpty() && before.back() == QChar::ParagraphSeparator && (from == 0 || held->at(from - 1) == QChar::ParagraphSeparator);
        auto [p, s] = narrow(!recorded || wholeLines);
        if (recorded && wholeLines && p + s == before.size() && p + s == after.size())
            std::tie(p, s) = narrow(false);
        // A character of two UTF-16 units is never split.
        if (p > 0 && before[p - 1].isHighSurrogate())
            --p;
        if (s > 0 && before[before.size() - s].isLowSurrogate())
            --s;
        held->replace(from, oldTo - from, after);
        // The characters the change wrote, as Qt holds them (a no-break space and a line separator
        // kept, a block's end as U+2029): the view's text reads them otherwise (the seventh round).
        edit->setProperty("editInserted", after.mid(p, after.size() - p - s));
        edit->setProperty("editAt", from + p);
        edit->setProperty("editRemoved", int(before.size()) - p - s);
        edit->setProperty("editAdded", int(after.size()) - p - s);
    });
    return true;
}

bool oficina_compose(QObject *edit, const QString &text)
{
    if (!edit)
        return false;
    QTextCharFormat underlined;
    underlined.setFontUnderline(true);
    const QList<QInputMethodEvent::Attribute> shown{QInputMethodEvent::Attribute(QInputMethodEvent::TextFormat, 0, int(text.size()), underlined)};
    QInputMethodEvent composing(text, shown);
    QCoreApplication::sendEvent(edit, &composing);
    // Dropped: nothing written.
    QInputMethodEvent dropped;
    QCoreApplication::sendEvent(edit, &dropped);
    return true;
}

bool oficina_commit(QObject *edit, const QString &text)
{
    if (!edit)
        return false;
    QInputMethodEvent committing;
    committing.setCommitString(text);
    QCoreApplication::sendEvent(edit, &committing);
    return true;
}

bool oficina_forget_steps(QObject *edit)
{
    if (!edit)
        return false;
    auto *quick = qobject_cast<QQuickTextDocument *>(edit->property("textDocument").value<QObject *>());
    QTextDocument *doc = quick ? quick->textDocument() : nullptr;
    if (!doc)
        return false;
    doc->clearUndoRedoStacks();
    edit->setProperty("oficinaSteps", QPoint(doc->availableUndoSteps(), doc->availableRedoSteps()));
    return true;
}

::std::int32_t oficina_run(::rust::Vec<::rust::String> args)
{
    std::vector<std::string> owned;
    for (const auto &a : args)
        owned.emplace_back(a.data(), a.size());
    if (owned.empty())
        owned.emplace_back("veredas-oficina");
#if defined(Q_OS_LINUX)
    // The platform (C-252; docs/questions.md Q372, ruled 2026-12-08, "X11 itself, Wayland later"):
    // X11 unless the person names one. Left alone, Qt 6.12 tries Wayland first wherever a
    // compositor answers, which Oficina does not claim until its window's tests run on a headless
    // Wayland compositor. The name goes first on the command line Qt reads, so a `-platform` the
    // person writes, read after it, still wins; and only when `QT_QPA_PLATFORM` names nothing
    // (unset or empty, as Qt reads it), since Qt puts the command line above that variable.
    if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORM"))
        owned.insert(owned.begin() + 1, {std::string("-platform"), std::string("xcb")});
#endif
    std::vector<char *> argv;
    for (auto &a : owned)
        argv.push_back(a.data());
    argv.push_back(nullptr);
    int argc = static_cast<int>(owned.size());

    QGuiApplication app(argc, argv.data());
    QGuiApplication::setApplicationName(QStringLiteral("Oficina"));

    KDDockWidgets::initFrontend(KDDockWidgets::FrontendType::QtQuick);
    QQmlApplicationEngine engine;
    KDDockWidgets::QtQuick::Platform::instance()->setQmlEngine(&engine);

#ifdef OFICINA_DRIVER
    // The tests' driver (the `driver` feature, never in a build that ships): Spix's server, started
    // only when a test names its port, a decimal number from 1 to 65535. Anything else starts none:
    // AnyRPC keeps only a port's low 16 bits (65536 would bind a port the system chooses), and Qt's
    // own integer reader takes octal and hexadecimal too.
    std::unique_ptr<spix::AnyRpcServer> server;
    std::unique_ptr<spix::QtQmlBot> bot;
    bool named = false;
    const ushort port = qEnvironmentVariable("OFICINA_SPIX_PORT").toUShort(&named, 10);
    if (named && port > 0) {
        server = std::make_unique<spix::AnyRpcServer>(port);
        bot = std::make_unique<spix::QtQmlBot>();
        bot->runTestServer(*server);
    }
#endif

    engine.loadFromModule("Oficina", "Main");
    if (engine.rootObjects().isEmpty())
        return 1;
    QObject *window = engine.rootObjects().constFirst();
    window->installEventFilter(new CloseGuard(window));
    return app.exec();
}
