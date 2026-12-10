#include "veredas-oficina/cpp/shell.h"

#include <algorithm>
#include <cstdint>
#include <memory>
#include <optional>
#include <utility>
#include <string>
#include <vector>

#include <QClipboard>
#include <QEvent>
#include <QGuiApplication>
#include <QInputMethodEvent>
#include <QMetaObject>
#include <QOffscreenSurface>
#include <QOpenGLContext>
#include <QOpenGLFunctions>
#include <QTextCharFormat>
#include <QPoint>
#include <QQmlApplicationEngine>
#include <QQuickTextDocument>
#include <QTextCursor>
#include <QTextDocument>
#include <QVariant>
#include <QtWebEngineQuick/QtWebEngineQuick>

#include <kddockwidgets/Config.h>
#include <kddockwidgets/qtquick/Platform.h>

#ifdef Q_OS_WIN
// Windows' headers, brought in by DXGI's, define `min` and `max` as macros unless told not to:
// they would stand for `std::min` and `std::max` below.
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <dxgi1_2.h>
#include <wrl/client.h>
#endif

#ifdef OFICINA_DRIVER
#include <cstdio>

#include <Spix/QtQmlBot.h>

#include "veredas-oficina/cpp/test_server.h"
#endif

namespace {

#ifdef OFICINA_DRIVER
// The port a test names for the driver: ASCII decimal digits alone, from 0 to 65535 (leading zeros
// read as zeros); nothing for anything else (a sign, a blank, another base, a trailing word).
std::optional<std::uint16_t> testPort(const QString &named)
{
    if (named.isEmpty())
        return std::nullopt;
    unsigned port = 0;
    for (const QChar c : named) {
        if (c < u'0' || c > u'9')
            return std::nullopt;
        port = port * 10 + (c.unicode() - u'0');
        if (port > 65535)
            return std::nullopt;
    }
    return static_cast<std::uint16_t>(port);
}
#endif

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

// What an input method's event (a composition begun, a commit) does to the text, as Qt's edit
// does it: the selection removed, then, at the caret, the event's replacement range replaced by
// its commit string. Qt reports the change as the caret's whole line, its end with it, so its
// watcher takes the change from here (C-253's ninth and tenth refute rounds).
struct Composing {
    bool inside = false;
    bool used = false;
    int selectionStart = 0;
    int selectionEnd = 0;
    int replacementStart = 0;
    int replacementLength = 0;
    int committed = 0;
};

// Marks the edit while it takes an input method's event, the event's change noted first: the
// event is handed to the edit here, inside the mark.
class ComposingMark : public QObject
{
public:
    ComposingMark(QObject *edit, std::shared_ptr<Composing> composing)
        : QObject(edit)
        , m_composing(std::move(composing))
    {
    }

protected:
    bool eventFilter(QObject *watched, QEvent *ev) override
    {
        if (ev->type() != QEvent::InputMethod || m_composing->inside)
            return QObject::eventFilter(watched, ev);
        const auto *im = static_cast<QInputMethodEvent *>(ev);
        Composing &c = *m_composing;
        c.inside = true;
        c.used = false;
        c.selectionStart = watched->property("selectionStart").toInt();
        c.selectionEnd = watched->property("selectionEnd").toInt();
        c.replacementStart = im->replacementStart();
        c.replacementLength = im->replacementLength();
        // As Qt's edit inserts it: a CR LF one line break (C-253's eleventh refute round).
        const QString commit = im->commitString();
        c.committed = int(commit.size() - commit.count(QStringLiteral("\r\n")));
        watched->event(ev);
        c.inside = false;
        return true;
    }

private:
    std::shared_ptr<Composing> m_composing;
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

// Whether a processor draws the window, asked before the first one (C-256, as the spike's point
// 6): on a platform with a screen, the adapter of the graphics API Qt Quick draws through. On Windows that is Direct3D 11 on the
// adapter Qt's RHI takes (the first DXGI lists, or the one `QT_D3D_ADAPTER_INDEX` names), unless
// `QSG_RHI_BACKEND` asks for OpenGL; elsewhere it is OpenGL, through a context made as Qt Quick
// makes its own. No OpenGL at all is drawing in software too.
constexpr const char *SOFTWARE[] = {"llvmpipe", "softpipe", "swrast", "SwiftShader", "GDI Generic", "Microsoft Basic Render", "WARP"};

bool namedSoftware(const QString &adapter)
{
    bool software = adapter.isEmpty();
    for (const char *name : SOFTWARE)
        software = software || adapter.contains(QLatin1String(name), Qt::CaseInsensitive);
    return software;
}

// What draws the window, and the window's word on it for a test to read: `software: <why>` or
// `GPU: <the adapter>`.
struct Drawing {
    bool software;
    QString said;
};

Drawing byAdapter(const QString &adapter, bool flagged)
{
    const bool software = flagged || namedSoftware(adapter);
    return {software, (software ? QStringLiteral("software: ") : QStringLiteral("GPU: ")) + adapter};
}

Drawing openGLDrawing()
{
    QOpenGLContext context;
    QOffscreenSurface surface;
    if (!context.create())
        return {true, QStringLiteral("software: no OpenGL context")};
    surface.setFormat(context.format());
    surface.create();
    if (!context.makeCurrent(&surface))
        return {true, QStringLiteral("software: no OpenGL context")};
    const auto *renderer = reinterpret_cast<const char *>(context.functions()->glGetString(GL_RENDERER));
    const QString adapter = QString::fromLatin1(renderer ? renderer : "");
    context.doneCurrent();
    return byAdapter(adapter, false);
}

#ifdef Q_OS_WIN
// WARP, Windows' rasteriser, is a software adapter by its flag, and by its ids (Microsoft's vendor
// 0x1414, device 0x8C: the Microsoft Basic Render Driver) where a flag is not set.
Drawing direct3DDrawing()
{
    Microsoft::WRL::ComPtr<IDXGIFactory1> factory;
    if (FAILED(CreateDXGIFactory1(IID_PPV_ARGS(&factory))))
        return {true, QStringLiteral("software: no DXGI factory")};
    const UINT wanted = qEnvironmentVariableIsSet("QT_D3D_ADAPTER_INDEX") ? UINT(qEnvironmentVariableIntValue("QT_D3D_ADAPTER_INDEX")) : 0;
    Microsoft::WRL::ComPtr<IDXGIAdapter1> adapter;
    if (FAILED(factory->EnumAdapters1(wanted, &adapter)))
        return {true, QStringLiteral("software: no Direct3D adapter")};
    DXGI_ADAPTER_DESC1 desc = {};
    if (FAILED(adapter->GetDesc1(&desc)))
        return {true, QStringLiteral("software: an adapter with no description")};
    const QString name = QString::fromWCharArray(desc.Description);
    const bool warp = (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE) != 0 || (desc.VendorId == 0x1414 && desc.DeviceId == 0x8C);
    return byAdapter(name, warp);
}
#endif

Drawing drawing()
{
    // A platform with no screen (`offscreen`, `minimal`) gives Qt Quick no GPU: its own renderer
    // draws. No context is made to ask, since one would reach for a display the platform does not
    // use (the one `DISPLAY` names, say).
    const QString platform = QGuiApplication::platformName();
    if (platform == QLatin1String("offscreen") || platform == QLatin1String("minimal"))
        return {true, QStringLiteral("software: the ") + platform + QStringLiteral(" platform has no screen")};
#ifdef Q_OS_WIN
    if (qEnvironmentVariable("QSG_RHI_BACKEND").compare(QLatin1String("opengl"), Qt::CaseInsensitive) != 0)
        return direct3DDrawing();
#endif
    return openGLDrawing();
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
    auto composing = std::make_shared<Composing>();
    edit->installEventFilter(new ComposingMark(edit, composing));
    // The undo stack's counts as last seen, kept on the edit, so that emptying the stack
    // (`oficina_forget_steps`) resets them with it.
    edit->setProperty("oficinaSteps", QPoint(doc->availableUndoSteps(), doc->availableRedoSteps()));
    QObject::connect(doc, &QTextDocument::contentsChange, edit, [edit, doc, held, composing](int at, int removed, int added) {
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
        int from = std::clamp(at, 0, oldLen);
        int oldTo = std::clamp(at + removed, from, oldLen);
        int newTo = std::clamp(at + added, from, std::max(from, newLen));
        // An input method's event's change, the first Qt records in it: the change the event
        // makes, as noted before it was handed over, when the text's length moved by as much.
        bool exact = false;
        if (recorded && composing->inside && !composing->used) {
            const Composing &c = *composing;
            composing->used = true;
            const int selected = c.selectionEnd - c.selectionStart;
            // The selection removed, the caret at its start; then the replacement range from the
            // caret, as Qt's cursor takes it: a place outside the text leaves the cursor where it
            // was (C-253's twelfth refute round).
            const int caret = c.selectionStart;
            const int len = oldLen - selected;
            int a = caret + c.replacementStart;
            if (a < 0 || a > len)
                a = caret;
            int b = a + c.replacementLength;
            if (b < 0 || b > len)
                b = a;
            if (b < a)
                std::swap(a, b);
            // The range in the text as it was, past the selection removed; the change is it alone
            // when nothing was selected, not the characters between it and the caret. With a
            // selection too, the two as one change over both: a line end between them is written
            // anew (rare: an input method sees the caret's line alone as its surrounding text).
            const int oa = a < caret ? a : a + selected;
            const int ob = b <= caret ? b : b + selected;
            const int f = selected > 0 ? std::min(c.selectionStart, oa) : oa;
            const int t = selected > 0 ? std::max(c.selectionEnd, ob) : ob;
            if (newLen - oldLen == c.committed - selected - (b - a) && 0 <= f && f <= t && t <= oldLen) {
                from = f;
                oldTo = t;
                newTo = t + (newLen - oldLen);
                exact = true;
            }
        }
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
        // An input method's change is the event's own, unnarrowed: a letter committed leaves its
        // line's end as it was (the eighth round), and what it removes or commits is that, not a
        // like character beside it (the tenth). Any other report Qt records keeps its block ends
        // as typed, over whole lines too (Return over a line selected from its start, the ninth);
        // one it does not record (a layout's, a composition shown) changes nothing it reads alike.
        auto [p, s] = exact ? std::pair<int, int>(0, 0) : narrow(!recorded);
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

bool oficina_commit(QObject *edit, const QString &text, int start, int length)
{
    if (!edit)
        return false;
    QInputMethodEvent committing;
    committing.setCommitString(text, start, length);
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

    // WebEngine shares its OpenGL context with Qt Quick: it is set up before the application.
    QtWebEngineQuick::initialize();
    QGuiApplication app(argc, argv.data());
    QGuiApplication::setApplicationName(QStringLiteral("Oficina"));

    // Drawing in software: Chromium told to leave the GPU alone, before WebEngine's first page reads
    // its flags (C-256). The one process variable set outside the Linux block below (C-252).
    const Drawing drawn = drawing();
    if (drawn.software) {
        QByteArray flags = qgetenv("QTWEBENGINE_CHROMIUM_FLAGS");
        flags.append(" --disable-gpu");
        qputenv("QTWEBENGINE_CHROMIUM_FLAGS", flags.trimmed());
    }

    KDDockWidgets::initFrontend(KDDockWidgets::FrontendType::QtQuick);
    QQmlApplicationEngine engine;
    KDDockWidgets::QtQuick::Platform::instance()->setQmlEngine(&engine);

#ifdef OFICINA_DRIVER
    // The tests' driver (the `driver` feature, never in a build that ships): Spix's commands served
    // on 127.0.0.1 (cpp/test_server.cpp), only when a test names a port, decimal digits alone from 0
    // (a port the system chooses) to 65535; anything else serves none. The port held is said on
    // the error output; a port that cannot be held ends the window, said, with 69 (EX_UNAVAILABLE).
    // The bot is declared first, so it outlives the server.
    std::unique_ptr<spix::QtQmlBot> bot;
    std::unique_ptr<spix::TestServer> server;
    if (const auto port = testPort(qEnvironmentVariable("OFICINA_SPIX_PORT"))) {
        bot = std::make_unique<spix::QtQmlBot>();
        std::uint16_t bound = 0;
        std::string why;
        server = oficina::serveTests(*bot, *port, bound, why);
        if (!server) {
            std::fprintf(stderr, "Oficina's test server cannot listen on 127.0.0.1:%u: %s\n", unsigned(*port), why.c_str());
            return 69;
        }
        std::fprintf(stderr, "Oficina's test server listens on 127.0.0.1:%u\n", unsigned(bound));
        std::fflush(stderr);
    }
#endif

    engine.loadFromModule("Oficina", "Main");
    if (engine.rootObjects().isEmpty())
        return 1;
    QObject *window = engine.rootObjects().constFirst();
    window->installEventFilter(new CloseGuard(window));
    // What draws it, for a test to read (C-256).
    window->setProperty("drawing", drawn.said);
    return app.exec();
}
