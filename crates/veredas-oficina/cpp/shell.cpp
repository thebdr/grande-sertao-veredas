#include "veredas-oficina/cpp/shell.h"

#include <memory>
#include <string>
#include <vector>

#include <QClipboard>
#include <QEvent>
#include <QGuiApplication>
#include <QMetaObject>
#include <QQmlApplicationEngine>
#include <QQuickTextDocument>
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
    // into `textChanged`: the place is set when QML reads the text.
    QObject::connect(doc, &QTextDocument::contentsChange, edit, [edit](int at, int removed, int added) {
        edit->setProperty("editAt", at);
        edit->setProperty("editRemoved", removed);
        edit->setProperty("editAdded", added);
    });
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
