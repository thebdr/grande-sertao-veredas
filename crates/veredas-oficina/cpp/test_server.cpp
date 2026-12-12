// The tests' driver's server (C-250): Spix's commands served over XML-RPC on HTTP, as Spix's own
// AnyRpcServer served them, by Oficina's code. AnyRPC, under that server, bound every interface,
// went on when its port was taken (another window had it, under the suite's load) with no socket at
// all, and handed that socket's -1 to `select`, which glibc ends by SIGABRT ("bit out of range 0 -
// FD_SETSIZE on fd_set"); `select` cannot watch a descriptor past FD_SETSIZE either. Here: 127.0.0.1
// alone, a port the system chooses when the test names 0 and reported to it, a port that cannot be
// held refused before anything is served, and `poll`, which has no such bound.

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#else
#include <arpa/inet.h>
#include <cerrno>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <sys/socket.h>
#include <unistd.h>
#endif

#include "veredas-oficina/cpp/test_server.h"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <climits>
#include <cmath>
#include <condition_variable>
#include <cstring>
#include <exception>
#include <functional>
#include <map>
#include <mutex>
#include <string>
#include <thread>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QGuiApplication>
#include <QLocale>
#include <QMetaObject>
#include <QQuickItem>
#include <QQuickWindow>
#include <QString>
#include <QStringList>
#include <QXmlStreamReader>

#include <Spix/Data/Geometry.h>
#include <Spix/Data/Variant.h>

namespace {

using spix::Variant;

#ifdef _WIN32
using Socket = SOCKET;
using PollFd = WSAPOLLFD;
const Socket NoSocket = INVALID_SOCKET;

int pollOn(PollFd *fds, unsigned n, int ms)
{
    return WSAPoll(fds, n, ms);
}

void closeSocket(Socket s)
{
    closesocket(s);
}

std::string lastError()
{
    return "Windows Sockets error " + std::to_string(WSAGetLastError());
}

// A socket the window's own children (the hosts it starts) do not get.
void keepFromChildren(Socket s)
{
    SetHandleInformation(reinterpret_cast<HANDLE>(s), HANDLE_FLAG_INHERIT, 0);
}

int sendSome(Socket s, const char *data, int n)
{
    return send(s, data, n, 0);
}
#else
using Socket = int;
using PollFd = pollfd;
const Socket NoSocket = -1;

int pollOn(PollFd *fds, unsigned n, int ms)
{
    return ::poll(fds, n, ms);
}

void closeSocket(Socket s)
{
    ::close(s);
}

std::string lastError()
{
    return std::strerror(errno);
}

void keepFromChildren(Socket s)
{
    ::fcntl(s, F_SETFD, ::fcntl(s, F_GETFD) | FD_CLOEXEC);
}

int sendSome(Socket s, const char *data, int n)
{
    // A client gone before its answer is written is not the window's end (no SIGPIPE).
    return static_cast<int>(::send(s, data, static_cast<size_t>(n), MSG_NOSIGNAL));
}
#endif

// How long a client may take between two pieces of its request, and the most a request may hold.
constexpr int ClientPatienceMs = 30000;
constexpr int StepMs = 200;
constexpr std::size_t MostRequest = 64u * 1024u * 1024u;
// How deep values may nest (arrays and structs): a deeper one is refused, so that its reading never
// runs past the thread's stack.
constexpr int MostDepth = 64;

// A request refused: XML-RPC's fault code and its words.
struct Refused {
    int code;
    std::string why;
};

std::string escaped(const std::string &s)
{
    std::string out;
    out.reserve(s.size());
    for (char c : s) {
        switch (c) {
        case '&': out += "&amp;"; break;
        case '<': out += "&lt;"; break;
        case '>': out += "&gt;"; break;
        // A reference, so that no reader's line-end normalisation changes it.
        case '\r': out += "&#13;"; break;
        default: out += c;
        }
    }
    return out;
}

void writeValue(std::string &out, const Variant &v)
{
    static_assert(Variant::TypeIndexCount == 9, "every type of Spix's Variant written");
    out += "<value>";
    switch (v.index()) {
    case Variant::Nullptr:
        out += "<nil/>";
        break;
    case Variant::Bool:
        out += std::get<bool>(v) ? "<boolean>1</boolean>" : "<boolean>0</boolean>";
        break;
    case Variant::Int: {
        const long long n = std::get<long long>(v);
        const bool small = n >= INT_MIN && n <= INT_MAX;
        out += small ? "<int>" : "<i8>";
        out += std::to_string(n);
        out += small ? "</int>" : "</i8>";
        break;
    }
    case Variant::Uint: {
        const unsigned long long n = std::get<unsigned long long>(v);
        const bool small = n <= static_cast<unsigned long long>(INT_MAX);
        out += small ? "<int>" : "<i8>";
        out += std::to_string(n);
        out += small ? "</int>" : "</i8>";
        break;
    }
    case Variant::Double:
        out += "<double>";
        out += QByteArray::number(std::get<double>(v), 'g', QLocale::FloatingPointShortest).toStdString();
        out += "</double>";
        break;
    case Variant::String:
        out += "<string>" + escaped(std::get<std::string>(v)) + "</string>";
        break;
    case Variant::Time: {
        const auto t = std::chrono::system_clock::to_time_t(std::get<std::chrono::time_point<std::chrono::system_clock>>(v));
        out += "<dateTime.iso8601>" + std::to_string(static_cast<long long>(t)) + "</dateTime.iso8601>";
        break;
    }
    case Variant::List:
        out += "<array><data>";
        for (const auto &item : std::get<Variant::ListType>(v))
            writeValue(out, item);
        out += "</data></array>";
        break;
    case Variant::Map:
        out += "<struct>";
        for (const auto &[name, item] : std::get<Variant::MapType>(v)) {
            out += "<member><name>" + escaped(name) + "</name>";
            writeValue(out, item);
            out += "</member>";
        }
        out += "</struct>";
        break;
    }
    out += "</value>";
}

std::string answered(const Variant &v)
{
    std::string out = "<?xml version=\"1.0\"?><methodResponse><params><param>";
    writeValue(out, v);
    out += "</param></params></methodResponse>";
    return out;
}

std::string fault(const Refused &r)
{
    Variant::MapType m;
    m["faultCode"] = Variant(static_cast<long long>(r.code));
    m["faultString"] = Variant(r.why);
    std::string out = "<?xml version=\"1.0\"?><methodResponse><fault>";
    writeValue(out, Variant(m));
    out += "</fault></methodResponse>";
    return out;
}

[[noreturn]] void malformed(const QString &why)
{
    throw Refused {-32700, "Not an XML-RPC call: " + why.toStdString()};
}

// From the end of a value's type element to `</value>`: blanks alone.
void closeValue(QXmlStreamReader &r)
{
    while (!r.atEnd()) {
        const auto t = r.readNext();
        if (t == QXmlStreamReader::Characters && r.isWhitespace())
            continue;
        if (t == QXmlStreamReader::EndElement && r.name() == u"value")
            return;
        break;
    }
    malformed(QStringLiteral("a value holds more than one thing"));
}

// One value, the reader at its `<value>`, `depth` values inside others; left at its `</value>`.
Variant readValue(QXmlStreamReader &r, int depth = 0)
{
    if (depth > MostDepth)
        malformed(QStringLiteral("values nested past %1").arg(MostDepth));
    QString text;
    while (!r.atEnd()) {
        const auto t = r.readNext();
        if (t == QXmlStreamReader::Characters) {
            text += r.text();
            continue;
        }
        // A value with no type is a string, every character of it.
        if (t == QXmlStreamReader::EndElement)
            return Variant(text.toStdString());
        if (t != QXmlStreamReader::StartElement)
            continue;
        if (!text.trimmed().isEmpty())
            malformed(QStringLiteral("text beside a value's type"));
        const QString type = r.name().toString();
        Variant v;
        if (type == u"string") {
            v = Variant(r.readElementText().toStdString());
        } else if (type == u"int" || type == u"i4" || type == u"i8") {
            bool ok = false;
            const qlonglong n = r.readElementText().trimmed().toLongLong(&ok, 10);
            if (!ok)
                malformed(QStringLiteral("an integer that does not read"));
            v = Variant(static_cast<long long>(n));
        } else if (type == u"boolean") {
            const QString b = r.readElementText().trimmed();
            if (b != u"0" && b != u"1")
                malformed(QStringLiteral("a boolean neither 0 nor 1"));
            v = Variant(b == u"1");
        } else if (type == u"double") {
            bool ok = false;
            const double d = r.readElementText().trimmed().toDouble(&ok);
            if (!ok)
                malformed(QStringLiteral("a double that does not read"));
            v = Variant(d);
        } else if (type == u"nil") {
            r.skipCurrentElement();
            v = Variant(nullptr);
        } else if (type == u"array") {
            Variant::ListType list;
            if (!r.readNextStartElement() || r.name() != u"data")
                malformed(QStringLiteral("an array without its data"));
            while (r.readNextStartElement()) {
                if (r.name() != u"value")
                    malformed(QStringLiteral("an array holding other than values"));
                list.push_back(readValue(r, depth + 1));
            }
            if (r.readNextStartElement())
                malformed(QStringLiteral("an array holding more than its data"));
            v = Variant(std::move(list));
        } else if (type == u"struct") {
            Variant::MapType map;
            while (r.readNextStartElement()) {
                if (r.name() != u"member" || !r.readNextStartElement() || r.name() != u"name")
                    malformed(QStringLiteral("a struct's member without its name"));
                const std::string name = r.readElementText().toStdString();
                if (!r.readNextStartElement() || r.name() != u"value")
                    malformed(QStringLiteral("a struct's member without its value"));
                map[name] = readValue(r, depth + 1);
                if (r.readNextStartElement())
                    malformed(QStringLiteral("a struct's member holding more"));
            }
            v = Variant(std::move(map));
        } else {
            malformed(QStringLiteral("a value of type ") + type);
        }
        if (r.hasError())
            malformed(r.errorString());
        closeValue(r);
        return v;
    }
    malformed(r.hasError() ? r.errorString() : QStringLiteral("a value not closed"));
}

struct Call {
    std::string method;
    std::vector<Variant> params;
};

Call readCall(const QByteArray &body)
{
    QXmlStreamReader r(body);
    Call call;
    if (!r.readNextStartElement() || r.name() != u"methodCall")
        malformed(QStringLiteral("no methodCall"));
    if (!r.readNextStartElement() || r.name() != u"methodName")
        malformed(QStringLiteral("no methodName"));
    call.method = r.readElementText().trimmed().toStdString();
    if (r.readNextStartElement()) {
        if (r.name() != u"params")
            malformed(QStringLiteral("other than params after the method's name"));
        while (r.readNextStartElement()) {
            if (r.name() != u"param" || !r.readNextStartElement() || r.name() != u"value")
                malformed(QStringLiteral("a param without its value"));
            call.params.push_back(readValue(r));
            if (r.readNextStartElement())
                malformed(QStringLiteral("a param holding more than one value"));
        }
    }
    if (r.hasError())
        malformed(r.errorString());
    return call;
}

// A call's parameters, each read as its method takes it.
struct Params {
    const std::string &method;
    const std::vector<Variant> &v;

    void count(std::size_t least, std::size_t most) const
    {
        if (v.size() < least || v.size() > most)
            throw Refused {-32602, method + ": " + std::to_string(v.size()) + " parameters"};
    }
    [[noreturn]] void wrong(std::size_t i, const char *what) const
    {
        throw Refused {-32602, method + ": parameter " + std::to_string(i + 1) + " is not " + what};
    }
    std::string str(std::size_t i) const
    {
        if (v[i].index() != Variant::String)
            wrong(i, "a string");
        return std::get<std::string>(v[i]);
    }
    long long integer(std::size_t i) const
    {
        if (v[i].index() != Variant::Int)
            wrong(i, "an integer");
        return std::get<long long>(v[i]);
    }
    double real(std::size_t i) const
    {
        if (v[i].index() == Variant::Int)
            return static_cast<double>(std::get<long long>(v[i]));
        if (v[i].index() != Variant::Double)
            wrong(i, "a number");
        return std::get<double>(v[i]);
    }
    Variant::ListType list(std::size_t i) const
    {
        if (v[i].index() != Variant::List)
            wrong(i, "an array");
        return std::get<Variant::ListType>(v[i]);
    }
    std::vector<std::string> strings(std::size_t i) const
    {
        std::vector<std::string> out;
        for (const auto &item : list(i)) {
            if (item.index() != Variant::String)
                wrong(i, "an array of strings");
            out.push_back(std::get<std::string>(item));
        }
        return out;
    }
};

// The names of `item` and of its ancestors, from the outermost, joined by `/`; empty for none.
QString namesOf(QQuickItem *item)
{
    QStringList names;
    for (QQuickItem *it = item; it; it = it->parentItem()) {
        if (!it->objectName().isEmpty())
            names.prepend(it->objectName());
    }
    return names.join(QLatin1Char('/'));
}

// Whether nothing under `item` can take a press outside its bounds, as Qt's delivery decides it when
// it reckons it afresh (`effectivelyClipsEventHandlingChildren`): the item clips, or each child that
// could take one (it accepts a button or has children) lies within its parent's bounds and holds the
// same of its own. Qt keeps its answer: an item moved out of its parent after Qt reckoned it is not
// reached by Qt's press, though reckoned here it is (the case box moved out of the trail's pane,
// C-250's `a_box_moved_out_of_its_pane_fails_by_name`), and the delivery check says where it went.
bool holdsItsChildren(QQuickItem *item)
{
    if (item->clip())
        return true;
    const QRectF bounds = item->boundingRect();
    for (QQuickItem *child : item->childItems()) {
        if (child->childItems().isEmpty() && child->acceptedMouseButtons() == Qt::NoButton)
            continue;
        if (!bounds.contains(child->mapRectToItem(item, child->boundingRect())) || !holdsItsChildren(child))
            return false;
    }
    return true;
}

// The item a left click at `scene` reaches under `item`, as Qt picks it: the topmost visible,
// enabled item accepting the left button whose bounds hold the point (children before their
// parent, the higher `z` and the later child first; a child may lie outside its parent's bounds,
// but outside an item that holds its children, nothing under it is reached). An item that lets
// clicks through (a layer drawn over others) is passed over. A prediction: the press itself is
// checked against the item that took it (`DeliveryWatch`).
QQuickItem *reached(QQuickItem *item, QPointF scene)
{
    const bool inside = item->contains(item->mapFromScene(scene));
    if (!inside && holdsItsChildren(item))
        return nullptr;
    QList<QQuickItem *> kids = item->childItems();
    std::stable_sort(kids.begin(), kids.end(), [](QQuickItem *a, QQuickItem *b) { return a->z() < b->z(); });
    for (auto it = kids.crbegin(); it != kids.crend(); ++it) {
        if (!(*it)->isVisible() || !(*it)->isEnabled())
            continue;
        if (QQuickItem *found = reached(*it, scene))
            return found;
    }
    return inside && (item->acceptedMouseButtons() & Qt::LeftButton) ? item : nullptr;
}

// The names of the item a left click at `scene` of the window named `window` reaches and of its
// ancestors, from the outermost, joined by `/`; empty when none.
QString reachedNames(const QString &window, QPointF scene)
{
    for (QWindow *w : QGuiApplication::topLevelWindows()) {
        auto *quick = qobject_cast<QQuickWindow *>(w);
        if (!quick || quick->objectName() != window)
            continue;
        return namesOf(reached(quick->contentItem(), scene));
    }
    return {};
}

// The item named `name` under `root`, as Spix finds an item of a path: the descendants searched
// depth first, each child before its own children and the earlier child first.
QQuickItem *namedUnder(QQuickItem *root, const QString &name)
{
    for (QQuickItem *child : root->childItems()) {
        if (child->objectName() == name)
            return child;
        if (QQuickItem *found = namedUnder(child, name))
            return found;
    }
    return nullptr;
}

// The item a path of Spix's names (`window/name/name...`, each name searched under the one before
// it, the first a top-level window's), or none.
QQuickItem *itemAtPath(const QString &path)
{
    const QStringList names = path.split(QLatin1Char('/'));
    for (QWindow *w : QGuiApplication::topLevelWindows()) {
        auto *quick = qobject_cast<QQuickWindow *>(w);
        if (!quick || quick->objectName() != names.first())
            continue;
        QQuickItem *item = quick->contentItem();
        for (qsizetype i = 1; item && i < names.size(); ++i)
            item = namedUnder(item, names[i]);
        return item;
    }
    return nullptr;
}

// Each view that holds `item` (a Flickable among its ancestors, a ScrollView's or a list's, the
// innermost first) scrolled as a person scrolls it, with its wheel or its bar, until the item lies
// inside it: just far enough to show it whole, or its middle at the view's middle where it is
// longer than the view, never past the content's ends. Whether a view moved. Read on the window's
// thread, the layout as it stands: content laid out later moves the item again, and the harness
// asks again (C-250).
bool scrolledToward(QQuickItem *item)
{
    bool moved = false;
    for (QQuickItem *view = item->parentItem(); view; view = view->parentItem()) {
        if (!view->inherits("QQuickFlickable"))
            continue;
        auto *content = view->property("contentItem").value<QQuickItem *>();
        if (!content)
            continue;
        const QRectF place = item->mapRectToItem(content, QRectF(QPointF(0, 0), item->size()));
        for (const bool down : {true, false}) {
            const char *at = down ? "contentY" : "contentX";
            const qreal span = down ? view->height() : view->width();
            const qreal start = down ? place.top() : place.left();
            const qreal end = down ? place.bottom() : place.right();
            const qreal now = view->property(at).toReal();
            qreal wanted = now;
            if (end - start > span)
                wanted = (start + end - span) / 2;
            else if (start < now)
                wanted = start;
            else if (end > now + span)
                wanted = end - span;
            const qreal first = view->property(down ? "originY" : "originX").toReal() - view->property(down ? "topMargin" : "leftMargin").toReal();
            const qreal last = std::max(first, view->property(down ? "originY" : "originX").toReal() + view->property(down ? "contentHeight" : "contentWidth").toReal()
                                                   + view->property(down ? "bottomMargin" : "rightMargin").toReal() - span);
            wanted = std::clamp(wanted, first, last);
            if (std::abs(wanted - now) >= 0.5) {
                view->setProperty(at, wanted);
                moved = true;
            }
        }
    }
    return moved;
}

// Which item took each press and each key, read on the window's thread as the event reaches a
// window: for a release, the item the window's mouse grab is on (the one that accepted the press);
// for a key or typed text, the item holding the keyboard's focus. An action the harness sends is
// checked against it, so one that went elsewhere is said by name, not lost.
class DeliveryWatch final : public QObject
{
public:
    struct Seen {
        long long count = 0;
        QString names;
    };
    Seen presses;
    Seen keys;

protected:
    bool eventFilter(QObject *watched, QEvent *event) override
    {
        auto *window = qobject_cast<QQuickWindow *>(watched);
        if (window && event->type() == QEvent::MouseButtonRelease)
            presses = {presses.count + 1, namesOf(window->mouseGrabberItem())};
        else if (window && event->type() == QEvent::KeyPress)
            keys = {keys.count + 1, namesOf(window->activeFocusItem())};
        return false;
    }
};

DeliveryWatch *deliveryWatch()
{
    static DeliveryWatch *watch = [] {
        auto *w = new DeliveryWatch;
        QCoreApplication::instance()->installEventFilter(w);
        return w;
    }();
    return watch;
}

class Server final : public spix::TestServer
{
public:
    Server(Socket socket)
        : m_socket(socket)
    {
    }

    ~Server() override
    {
        // The loop ends within a step, after the request it is answering. A request that waits on
        // the window's commands when the window has ended would wait on: the tests ask nothing of
        // a window ending (their drop asks `quit`, which waits on nothing, and then waits).
        m_running.store(false);
        std::unique_lock<std::mutex> lock(m_mutex);
        m_ended.wait(lock, [this] { return m_exited; });
        closeSocket(m_socket);
    }

protected:
    void executeTest() override
    {
        while (m_running.load()) {
            PollFd p {};
            p.fd = m_socket;
            p.events = POLLIN;
            const int n = pollOn(&p, 1, StepMs);
            if (n < 0)
                std::this_thread::sleep_for(std::chrono::milliseconds(StepMs));
            if (n <= 0)
                continue;
#ifdef __linux__
            // Close-on-exec from its making: a host the window starts on another thread meanwhile
            // never gets it.
            const Socket client = ::accept4(m_socket, nullptr, nullptr, SOCK_CLOEXEC);
#else
            const Socket client = ::accept(m_socket, nullptr, nullptr);
#endif
            if (client == NoSocket)
                continue;
            keepFromChildren(client);
            serve(client);
            closeSocket(client);
        }
        {
            std::lock_guard<std::mutex> lock(m_mutex);
            m_exited = true;
        }
        m_ended.notify_all();
    }

private:
    // Waits for `client` to have something to read, in steps, while the server runs.
    bool readable(Socket client)
    {
        for (int waited = 0; waited < ClientPatienceMs && m_running.load(); waited += StepMs) {
            PollFd p {};
            p.fd = client;
            p.events = POLLIN;
            const int n = pollOn(&p, 1, StepMs);
            if (n > 0)
                return true;
            if (n < 0)
                return false;
        }
        return false;
    }

    void serve(Socket client)
    {
        std::string raw;
        std::size_t headEnd = std::string::npos;
        std::size_t length = 0;
        bool lengthNamed = false;
        char buf[16384];
        while (true) {
            if (headEnd == std::string::npos) {
                headEnd = raw.find("\r\n\r\n");
                if (headEnd != std::string::npos) {
                    QByteArray head = QByteArray::fromStdString(raw.substr(0, headEnd)).toLower();
                    for (const QByteArray &line : head.split('\n')) {
                        if (line.startsWith("content-length:")) {
                            length = line.mid(15).trimmed().toULongLong(&lengthNamed);
                        }
                    }
                    headEnd += 4;
                    if (!lengthNamed || length > MostRequest) {
                        reply(client, "400 Bad Request", std::string());
                        return;
                    }
                }
            }
            if (headEnd != std::string::npos && raw.size() >= headEnd + length)
                break;
            if (raw.size() > MostRequest || !readable(client))
                return;
            const auto got = ::recv(client, buf, static_cast<int>(sizeof buf), 0);
            if (got <= 0)
                return;
            raw.append(buf, static_cast<std::size_t>(got));
        }
        const QByteArray body = QByteArray::fromStdString(raw.substr(headEnd, length));
        std::string out;
        try {
            const Call call = readCall(body);
            out = answered(dispatch(call));
        } catch (const Refused &r) {
            out = fault(r);
        } catch (const std::exception &e) {
            out = fault(Refused {-32603, e.what()});
        }
        reply(client, "200 OK", out);
    }

    void reply(Socket client, const char *status, const std::string &body)
    {
        std::string out = std::string("HTTP/1.1 ") + status + "\r\nContent-Type: text/xml\r\nContent-Length: "
            + std::to_string(body.size()) + "\r\nConnection: close\r\n\r\n" + body;
        std::size_t sent = 0;
        while (sent < out.size()) {
            const int n = sendSome(client, out.data() + sent, static_cast<int>(std::min<std::size_t>(out.size() - sent, INT_MAX)));
            if (n <= 0)
                return;
            sent += static_cast<std::size_t>(n);
        }
    }

    // Spix's commands, by the names and parameters its own server took.
    Variant dispatch(const Call &call)
    {
        const Params p {call.method, call.params};
        const std::string &m = call.method;
        if (m == "wait") {
            p.count(1, 1);
            wait(std::chrono::milliseconds(p.integer(0)));
        } else if (m == "mouseClick") {
            p.count(1, 1);
            mouseClick(p.str(0));
        } else if (m == "mouseClickWithButton") {
            p.count(2, 3);
            const auto modifiers = p.v.size() == 3 ? static_cast<spix::KeyModifier>(p.integer(2)) : spix::KeyModifiers::None;
            mouseClick(p.str(0), static_cast<spix::MouseButton>(p.integer(1)), modifiers);
        } else if (m == "mouseClickWithOffset") {
            p.count(3, 3);
            mouseClick(p.str(0), spix::Point(0, 0), spix::Point(p.real(1), p.real(2)));
        } else if (m == "mouseClickWithProportion") {
            p.count(3, 3);
            mouseClick(p.str(0), spix::Point(p.real(1), p.real(2)));
        } else if (m == "mouseBeginDrag") {
            p.count(1, 1);
            mouseBeginDrag(p.str(0));
        } else if (m == "mouseEndDrag") {
            p.count(1, 1);
            mouseEndDrag(p.str(0));
        } else if (m == "mouseDropUrls") {
            p.count(2, 2);
            mouseDropUrls(p.str(0), p.strings(1));
        } else if (m == "inputText") {
            p.count(2, 2);
            inputText(p.str(0), p.str(1));
        } else if (m == "enterKey") {
            p.count(3, 3);
            enterKey(p.str(0), static_cast<int>(p.integer(1)), static_cast<unsigned>(p.integer(2)));
        } else if (m == "getStringProperty") {
            p.count(2, 2);
            return Variant(getStringProperty(p.str(0), p.str(1)));
        } else if (m == "setStringProperty") {
            p.count(3, 3);
            setStringProperty(p.str(0), p.str(1), p.str(2));
        } else if (m == "invokeMethod") {
            p.count(3, 3);
            return invokeMethod(p.str(0), p.str(1), p.list(2));
        } else if (m == "getBoundingBox") {
            p.count(1, 1);
            const spix::Rect b = getBoundingBox(p.str(0));
            return Variant(Variant::ListType {Variant(b.topLeft.x), Variant(b.topLeft.y), Variant(b.size.width), Variant(b.size.height)});
        } else if (m == "existsAndVisible") {
            p.count(1, 1);
            return Variant(existsAndVisible(p.str(0)));
        } else if (m == "waitForItem") {
            p.count(2, 2);
            return Variant(waitForItem(p.str(0), std::chrono::milliseconds(p.integer(1))));
        } else if (m == "getErrors") {
            p.count(0, 0);
            Variant::ListType errors;
            for (auto &e : getErrors())
                errors.emplace_back(std::move(e));
            return Variant(std::move(errors));
        } else if (m == "takeScreenshot") {
            p.count(2, 2);
            takeScreenshot(p.str(0), p.str(1));
        } else if (m == "takeScreenshotAsBase64") {
            p.count(1, 1);
            return Variant(takeScreenshotAsBase64(p.str(0)));
        } else if (m == "hitAt") {
            // Not Spix's: where a click at a point of a window lands (the tests' harness asks it
            // before a click), read on the window's thread.
            p.count(3, 3);
            const QString window = QString::fromStdString(p.str(0));
            const QPointF at(p.real(1), p.real(2));
            QString names;
            QMetaObject::invokeMethod(qApp, [&] { names = reachedNames(window, at); }, Qt::BlockingQueuedConnection);
            return Variant(names.toStdString());
        } else if (m == "bringIntoView") {
            // Not Spix's: the views that hold the item a path names scrolled until it lies inside
            // them, as a person scrolls to it (the harness asks it while a click's target is not
            // ready), on the window's thread; whether a view moved, false where the path names none.
            p.count(1, 1);
            const QString path = QString::fromStdString(p.str(0));
            bool moved = false;
            QMetaObject::invokeMethod(qApp, [&] {
                if (QQuickItem *item = itemAtPath(path))
                    moved = scrolledToward(item);
            }, Qt::BlockingQueuedConnection);
            return Variant(moved);
        } else if (m == "pressesSeen" || m == "keysSeen") {
            // Not Spix's: how many releases (or keys) have reached a window, and which item held
            // the last press (or the keyboard's focus at the last key): [count, names], read on the
            // window's thread.
            p.count(0, 0);
            DeliveryWatch::Seen seen;
            const bool presses = m == "pressesSeen";
            QMetaObject::invokeMethod(qApp, [&] { seen = presses ? deliveryWatch()->presses : deliveryWatch()->keys; }, Qt::BlockingQueuedConnection);
            return Variant(Variant::ListType {Variant(seen.count), Variant(seen.names.toStdString())});
        } else if (m == "quit") {
            p.count(0, 0);
            quit();
        } else if (m == "command") {
            // Spix calls a generic command's handler unchecked, and Oficina sets none: refused
            // here rather than ending the window.
            throw Refused {-32601, "No method command: Oficina's window takes no generic command"};
        } else {
            throw Refused {-32601, "No method " + m};
        }
        return Variant(nullptr);
    }

    Socket m_socket;
    std::atomic<bool> m_running {true};
    std::mutex m_mutex;
    std::condition_variable m_ended;
    bool m_exited = false;
};

} // namespace

namespace oficina {

std::unique_ptr<spix::TestServer> serveTests(spix::QtQmlBot &bot, std::uint16_t port, std::uint16_t &bound,
                                             std::string &why)
{
#ifdef _WIN32
    WSADATA data;
    if (const int e = WSAStartup(MAKEWORD(2, 2), &data); e != 0) {
        why = "Windows Sockets error " + std::to_string(e);
        return nullptr;
    }
    const Socket s = WSASocketW(AF_INET, SOCK_STREAM, IPPROTO_TCP, nullptr, 0, WSA_FLAG_NO_HANDLE_INHERIT);
#elif defined(__linux__)
    const Socket s = ::socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
#else
    const Socket s = ::socket(AF_INET, SOCK_STREAM, 0);
#endif
    if (s == NoSocket) {
        why = lastError();
        return nullptr;
    }
    keepFromChildren(s);
#ifdef _WIN32
    // Nobody else may bind the port beside it, with or without SO_REUSEADDR.
    const BOOL exclusive = TRUE;
    setsockopt(s, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, reinterpret_cast<const char *>(&exclusive), sizeof exclusive);
#else
    // A port named again soon after a former window's connections closed is free to bind.
    const int reuse = 1;
    setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &reuse, sizeof reuse);
#endif
    sockaddr_in at {};
    at.sin_family = AF_INET;
    at.sin_port = htons(port);
    at.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    socklen_t size = sizeof at;
    if (::bind(s, reinterpret_cast<const sockaddr *>(&at), sizeof at) != 0 || ::listen(s, 16) != 0
        || ::getsockname(s, reinterpret_cast<sockaddr *>(&at), &size) != 0) {
        why = lastError();
        closeSocket(s);
        return nullptr;
    }
    bound = ntohs(at.sin_port);
    // The delivery watch made on the window's thread, before any action.
    deliveryWatch();
    auto server = std::make_unique<Server>(s);
    bot.runTestServer(*server);
    return server;
}

} // namespace oficina
