// A kept run's record drawn as a document (C-259): what the model says the document holds
// (`veredas_oficina::record::document`, a JSON object of blocks) laid out line by line and written
// by Qt's own PDF writer, PDF/A-1b, on A4 pages with the record's name, its verdict and its standing
// at each page's head and its folder and the page's number at its foot. The text is shaped by
// QtGui's text layout and the pages are cut here, between two lines or two rows of a table, never
// through one: each line is drawn once, on one page, inside the band between the head and the foot
// (Qt's own paginating document drew a line at a page's edge on both pages, the copy cut out of
// sight but kept in the file, and laid a table out again for each cell it took: C-259's first
// refute round). Both are QtGui's, which the window already loads: the release ships nothing more
// for it. Every text is laid out as its characters, never read as markup (the review's entry 34).
#include "veredas-oficina/cpp/shell.h"

#include <algorithm>
#include <deque>
#include <functional>
#include <memory>
#include <vector>

#include <QColor>
#include <QDir>
#include <QFont>
#include <QFontDatabase>
#include <QFontMetricsF>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMarginsF>
#include <QPageLayout>
#include <QPageSize>
#include <QPainter>
#include <QPdfWriter>
#include <QPen>
#include <QSaveFile>
#include <QStandardPaths>
#include <QString>
#include <QStringList>
#include <QTextLayout>
#include <QTextOption>

namespace {

struct Fonts
{
    QFont body, small, mono, bold, smallBold, title, subtitle, heading, subheading, edge;
};

// A font with no ligature: a record's words come back out of the document as written (`fi`
// extracted as two letters, never as one sign), so a search finds them.
QFont plain(QFont font)
{
    for (const QFont::Tag tag : {QFont::Tag("liga"), QFont::Tag("clig"), QFont::Tag("dlig"), QFont::Tag("hlig")})
        font.setFeature(tag, 0);
    return font;
}

// The system's own fonts, at the document's sizes in points.
Fonts fonts()
{
    Fonts f;
    f.body = plain(QFontDatabase::systemFont(QFontDatabase::GeneralFont));
    f.body.setPointSizeF(9.5);
    f.small = f.body;
    f.small.setPointSizeF(7.5);
    f.mono = plain(QFontDatabase::systemFont(QFontDatabase::FixedFont));
    f.mono.setPointSizeF(8);
    f.bold = f.body;
    f.bold.setBold(true);
    f.smallBold = f.small;
    f.smallBold.setBold(true);
    f.title = f.body;
    f.title.setPointSizeF(18);
    f.title.setBold(true);
    f.subtitle = f.body;
    f.subtitle.setPointSizeF(12.5);
    f.heading = f.body;
    f.heading.setPointSizeF(12.5);
    f.heading.setBold(true);
    f.subheading = f.body;
    f.subheading.setPointSizeF(10);
    f.subheading.setBold(true);
    f.edge = f.body;
    f.edge.setPointSizeF(7.5);
    return f;
}

// One line of a laid-out text, at its height within the text.
struct Placed
{
    const QTextLayout *layout;
    int index;
    qreal y;
    qreal height;
};

// Texts laid out for the writer (its pixels, its fonts' sizes), kept until the pages are drawn.
class Texts
{
public:
    Texts(const QPaintDevice *device, qreal tab)
        : m_device(device)
        , m_tab(tab)
    {
    }

    // `text` laid out in lines no wider than `width`, wrapping between words, or anywhere a word
    // is wider than the line.
    const QTextLayout *lay(const QString &text, const QFont &font, qreal width, Qt::Alignment align = Qt::AlignLeft)
    {
        auto layout = std::make_unique<QTextLayout>(text, font, m_device);
        QTextOption option(align);
        option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
        option.setTabStopDistance(m_tab);
        layout->setTextOption(option);
        layout->beginLayout();
        qreal y = 0;
        for (QTextLine line = layout->createLine(); line.isValid(); line = layout->createLine()) {
            line.setLineWidth(std::max<qreal>(width, 1));
            line.setPosition(QPointF(0, y));
            y += line.height();
        }
        layout->endLayout();
        m_kept.push_back(std::move(layout));
        return m_kept.back().get();
    }

    // A text's lines, each of its own lines (a line feed, or a carriage return and a line feed,
    // ends one) laid out to `width`, one under the other.
    std::vector<Placed> lines(const QString &text, const QFont &font, qreal width)
    {
        std::vector<Placed> out;
        qreal y = 0;
        for (QString part : text.split(QLatin1Char('\n'))) {
            if (part.endsWith(QLatin1Char('\r')))
                part.chop(1);
            const QTextLayout *layout = lay(part, font, width);
            for (int i = 0; i < layout->lineCount(); ++i) {
                const qreal h = layout->lineAt(i).height();
                out.push_back({layout, i, y, h});
                y += h;
            }
        }
        return out;
    }

private:
    const QPaintDevice *m_device;
    qreal m_tab;
    std::deque<std::unique_ptr<QTextLayout>> m_kept;
};

qreal heightOf(const QTextLayout *layout)
{
    qreal h = 0;
    for (int i = 0; i < layout->lineCount(); ++i)
        h += layout->lineAt(i).height();
    return h;
}

// What a page draws, in the body's own place: a text's line with its top at `at`, a ground, a rule.
struct Op
{
    enum Kind { Line, Ground, Rule } kind;
    const QTextLayout *layout;
    int index;
    QPointF at;
    QPointF to;
};
using Page = std::vector<Op>;

// An indivisible piece of the document, laid out: the space before it (none at a page's top), its
// height, whether it stays on the page of the piece after it (a heading, a table's head), the table
// whose row it is (that table's head drawn again at the top of a page it begins), and its drawing.
struct Unit
{
    qreal above = 0;
    qreal height = 0;
    bool keep = false;
    int table = -1;
    bool head = false;
    std::function<void(Page &, qreal)> draw;
};

// The document's pieces, in order, from the model's blocks.
class Builder
{
public:
    Builder(Texts &texts, const Fonts &fonts, const QPaintDevice *device, qreal width, qreal body, qreal pt)
        : m_texts(texts)
        , m_fonts(fonts)
        , m_device(device)
        , m_width(width)
        , m_body(body)
        , m_pt(pt)
    {
    }

    std::vector<Unit> units;
    // Each table's head, by the table's number: the index of its unit, or -1.
    std::vector<int> heads;

    // A paragraph in `font`, `above` and `below` points around it, each line a piece; a heading's
    // lines stay on the page of what follows them.
    void paragraph(const QString &text, const QFont &font, qreal above, qreal below, bool heading)
    {
        bool first = true;
        for (const Placed &p : m_texts.lines(text, font, m_width)) {
            Unit u;
            u.above = first ? m_below + above * m_pt : 0;
            u.height = p.height;
            u.keep = heading;
            const QTextLayout *layout = p.layout;
            const int index = p.index;
            u.draw = [layout, index](Page &page, qreal y) { page.push_back({Op::Line, layout, index, QPointF(0, y), {}}); };
            units.push_back(std::move(u));
            first = false;
        }
        m_below = below * m_pt;
    }

    // A table: its head on a grey ground (when `ruled`; a table of fields has none, its names in
    // bold), drawn again at the top of each page it runs onto, then its rows, each a piece, a row
    // taller than a page cut between two of its cells' lines. Each column takes its share of the
    // width when `widths` names one per column, else what its widest text asks, shared fairly
    // when they ask more than the page has.
    void table(const QJsonArray &head, const QJsonArray &rows, const QJsonArray &widths, bool small, bool ruled)
    {
        const int columns = int(head.size());
        if (columns == 0)
            return;
        const qreal pad = 2 * m_pt;
        QFont cellFont = small ? m_fonts.small : m_fonts.body;
        QFont headFont = small ? m_fonts.smallBold : m_fonts.bold;
        const auto fontOf = [&](bool isHead, int c) -> const QFont & { return isHead ? headFont : (!ruled && c == 0 ? m_fonts.bold : cellFont); };

        std::vector<qreal> w(columns, 0);
        if (widths.size() == columns) {
            for (int c = 0; c < columns; ++c)
                w[c] = m_width * widths[c].toDouble() / 100;
        } else {
            // What each column's widest line asks, its padding with it, in the table's type.
            std::vector<qreal> asks(columns, 0);
            qreal total = 0;
            const auto measure = [&] {
                const QFontMetricsF headMetrics(headFont, m_device), cellMetrics(cellFont, m_device);
                const auto ask = [&](const QString &text, const QFontMetricsF &m) {
                    qreal widest = 0;
                    for (const QString &part : text.split(QLatin1Char('\n')))
                        widest = std::max(widest, m.horizontalAdvance(part));
                    return widest + 2 * pad + m.averageCharWidth();
                };
                for (int c = 0; c < columns; ++c)
                    asks[c] = ask(head[c].toString(), headMetrics);
                for (const QJsonValue &r : rows) {
                    const QJsonArray row = r.toArray();
                    for (int c = 0; c < columns && c < row.size(); ++c)
                        asks[c] = std::max(asks[c], ask(row[c].toString(), cellMetrics));
                }
                total = 0;
                for (qreal a : asks)
                    total += a;
            };
            measure();
            // A table wider than the page is set in a smaller type first, 5.5 points at the
            // least, so its values stay whole on their lines; past that, its columns share the
            // width and a value wraps.
            if (total > m_width) {
                const qreal padding = columns * 2 * pad;
                const qreal scale = std::clamp((m_width - padding) / std::max<qreal>(total - padding, 1), 5.5 / cellFont.pointSizeF(), 1.0);
                cellFont.setPointSizeF(cellFont.pointSizeF() * scale);
                headFont.setPointSizeF(headFont.pointSizeF() * scale);
                measure();
            }
            if (total <= m_width) {
                for (int c = 0; c < columns; ++c)
                    w[c] = asks[c] * m_width / total;
            } else {
                // A column asking less than an even share takes what it asks; the others share the rest.
                std::vector<int> open(columns);
                for (int c = 0; c < columns; ++c)
                    open[c] = c;
                qreal left = m_width;
                for (bool settled = false; !settled;) {
                    settled = true;
                    const qreal share = left / qreal(open.size());
                    for (auto it = open.begin(); it != open.end();) {
                        if (asks[*it] <= share) {
                            w[*it] = asks[*it];
                            left -= asks[*it];
                            it = open.erase(it);
                            settled = false;
                        } else {
                            ++it;
                        }
                    }
                    if (open.empty())
                        break;
                }
                for (int c : open)
                    w[c] = left / qreal(open.size());
            }
        }
        std::vector<qreal> x(columns + 1, 0);
        for (int c = 0; c < columns; ++c)
            x[c + 1] = x[c] + w[c];

        const int table = int(heads.size());
        heads.push_back(-1);
        qreal headHeight = 0;
        // The table's first piece takes the space the block before asks, and 3 points.
        bool opening = true;
        const auto row = [&](const QJsonArray &texts, bool isHead) {
            std::vector<std::vector<Placed>> cells(columns);
            for (int c = 0; c < columns; ++c)
                cells[c] = m_texts.lines(c < texts.size() ? texts[c].toString() : QString(), fontOf(isHead, c), w[c] - 2 * pad);
            // No piece taller than a page leaves room for: the page less the table's head.
            const qreal limit = std::max<qreal>(m_body - (isHead ? 0 : headHeight) - 2 * pad, 1);
            std::vector<size_t> next(columns, 0);
            for (;;) {
                std::vector<size_t> from(next), to(next);
                std::vector<qreal> base(columns, 0);
                qreal height = 0;
                for (int c = 0; c < columns; ++c) {
                    const auto &lines = cells[c];
                    if (from[c] >= lines.size())
                        continue;
                    base[c] = lines[from[c]].y;
                    // At least one line, then each that still fits.
                    to[c] = from[c] + 1;
                    while (to[c] < lines.size() && lines[to[c]].y + lines[to[c]].height - base[c] <= limit)
                        ++to[c];
                    height = std::max(height, lines[to[c] - 1].y + lines[to[c] - 1].height - base[c]);
                }
                Unit u;
                u.above = opening ? m_below + 3 * m_pt : 0;
                opening = false;
                u.height = height + 2 * pad;
                u.keep = isHead;
                u.table = ruled ? table : -1;
                u.head = isHead;
                u.draw = [cells, from, to, base, x, pad, isHead, ruled, h = u.height](Page &page, qreal y) {
                    if (isHead)
                        page.push_back({Op::Ground, nullptr, 0, QPointF(0, y), QPointF(x.back(), y + h)});
                    for (size_t c = 0; c < cells.size(); ++c)
                        for (size_t k = from[c]; k < to[c]; ++k)
                            page.push_back({Op::Line, cells[c][k].layout, cells[c][k].index, QPointF(x[c] + pad, y + pad + cells[c][k].y - base[c]), {}});
                    if (ruled) {
                        page.push_back({Op::Rule, nullptr, 0, QPointF(0, y), QPointF(x.back(), y)});
                        page.push_back({Op::Rule, nullptr, 0, QPointF(0, y + h), QPointF(x.back(), y + h)});
                        for (qreal at : x)
                            page.push_back({Op::Rule, nullptr, 0, QPointF(at, y), QPointF(at, y + h)});
                    }
                };
                if (isHead) {
                    heads[table] = int(units.size());
                    headHeight = u.height;
                }
                units.push_back(std::move(u));
                next = to;
                bool done = true;
                for (int c = 0; c < columns; ++c)
                    done = done && next[c] >= cells[c].size();
                if (done)
                    break;
            }
        };
        if (ruled)
            row(head, true);
        for (const QJsonValue &r : rows)
            row(r.toArray(), false);
        m_below = 3 * m_pt;
    }

private:
    Texts &m_texts;
    const Fonts &m_fonts;
    const QPaintDevice *m_device;
    qreal m_width;
    qreal m_body;
    qreal m_pt;
    // The space the block before asks after it, added before the next.
    qreal m_below = 0;
};

// The pieces cut into pages of `body` height: a piece begins a new page when it, with the pieces
// that stay with it, does not fit below what the page holds; a table's row beginning a page has its
// table's head drawn above it.
std::vector<Page> paginate(const std::vector<Unit> &units, const std::vector<int> &heads, qreal body)
{
    std::vector<Page> pages(1);
    qreal y = 0;
    for (size_t i = 0; i < units.size(); ++i) {
        const Unit &u = units[i];
        qreal need = u.height;
        for (size_t j = i; j + 1 < units.size() && units[j].keep; ++j)
            need += units[j + 1].above + units[j + 1].height;
        if (y > 0 && y + u.above + need > body) {
            pages.emplace_back();
            y = 0;
        }
        if (y == 0 && u.table >= 0 && !u.head && heads[u.table] >= 0) {
            const Unit &head = units[heads[u.table]];
            head.draw(pages.back(), y);
            y += head.height;
        } else if (y > 0) {
            y += u.above;
        }
        u.draw(pages.back(), y);
        y += u.height;
    }
    return pages;
}

} // namespace

std::int32_t oficina_draw_pdf(const QString &document, const QString &path, QString &error)
{
    QJsonParseError parsed;
    const QJsonDocument json = QJsonDocument::fromJson(document.toUtf8(), &parsed);
    if (!json.isObject()) {
        error = QStringLiteral("the document to draw is no JSON object: %1").arg(parsed.errorString());
        return -1;
    }
    const QJsonObject d = json.object();
    // Written whole or not at all: a save file renamed over the path once every page is drawn.
    QSaveFile file(path);
    if (!file.open(QIODevice::WriteOnly)) {
        error = QStringLiteral("%1 cannot be written: %2").arg(path, file.errorString());
        return -1;
    }
    QPdfWriter writer(&file);
    writer.setPdfVersion(QPagedPaintDevice::PdfVersion_A1b);
    writer.setTitle(d.value(QStringLiteral("title")).toString());
    writer.setCreator(d.value(QStringLiteral("creator")).toString());
    writer.setPageLayout(QPageLayout(QPageSize(QPageSize::A4), QPageLayout::Portrait, QMarginsF(18, 14, 18, 14), QPageLayout::Millimeter));
    // A point in the writer's pixels.
    const qreal pt = writer.resolution() / 72.0;
    const Fonts f = fonts();
    Texts texts(&writer, QFontMetricsF(f.mono, &writer).horizontalAdvance(QLatin1Char(' ')) * 4);

    const QRectF page = writer.pageLayout().paintRectPixels(writer.resolution());
    const qreal width = page.width();
    // The head and the foot, whole, wrapped where they are long (a test's id runs to 64
    // characters): the band between them is the body's.
    const QJsonArray header = d.value(QStringLiteral("header")).toArray();
    const QTextLayout *headLeft = texts.lay(header.size() > 0 ? header[0].toString() : QString(), f.edge, width * 0.6);
    const QTextLayout *headRight = texts.lay(header.size() > 1 ? header[1].toString() : QString(), f.edge, width * 0.38, Qt::AlignRight);
    const QTextLayout *footLeft = texts.lay(d.value(QStringLiteral("footer")).toString(), f.edge, width * 0.76);
    const qreal gap = 4 * pt;
    const qreal headHeight = std::max(heightOf(headLeft), heightOf(headRight));
    const qreal footHeight = std::max(heightOf(footLeft), QFontMetricsF(f.edge, &writer).height());
    const qreal top = headHeight + 2 * gap;
    const qreal body = page.height() - top - footHeight - 2 * gap;

    Builder build(texts, f, &writer, width, body, pt);
    const QJsonArray blocks = d.value(QStringLiteral("blocks")).toArray();
    for (const QJsonValue &value : blocks) {
        const QJsonObject b = value.toObject();
        const QString kind = b.value(QStringLiteral("kind")).toString();
        const QString words = b.value(QStringLiteral("text")).toString();
        if (kind == QLatin1String("title"))
            build.paragraph(words, f.title, 0, 2, false);
        else if (kind == QLatin1String("subtitle"))
            build.paragraph(words, f.subtitle, 0, 8, false);
        else if (kind == QLatin1String("heading"))
            build.paragraph(words, f.heading, 12, 3, true);
        else if (kind == QLatin1String("subheading"))
            build.paragraph(words, f.subheading, 8, 2, true);
        else if (kind == QLatin1String("para"))
            build.paragraph(words, f.body, 2, 2, false);
        else if (kind == QLatin1String("code"))
            build.paragraph(words, f.mono, 2, 2, false);
        else if (kind == QLatin1String("fields"))
            build.table(QJsonArray{QString(), QString()}, b.value(QStringLiteral("rows")).toArray(), QJsonArray{24, 76}, false, false);
        else if (kind == QLatin1String("table"))
            build.table(b.value(QStringLiteral("head")).toArray(), b.value(QStringLiteral("rows")).toArray(), b.value(QStringLiteral("widths")).toArray(), b.value(QStringLiteral("small")).toBool(), true);
        else {
            error = QStringLiteral("the document holds a block of kind `%1`, which is not drawn").arg(kind);
            file.cancelWriting();
            return -1;
        }
    }
    const std::vector<Page> pages = paginate(build.units, build.heads, body);
    const int count = int(pages.size());

    QPainter painter;
    if (!painter.begin(&writer)) {
        error = QStringLiteral("%1 cannot be drawn on").arg(path);
        file.cancelWriting();
        return -1;
    }
    QPen rule(QColor(0x88, 0x88, 0x88));
    rule.setWidthF(0.5 * pt);
    const QPen ink(Qt::black);
    const auto drawText = [&](const QTextLayout *layout, int index, QPointF at) {
        const QTextLine line = layout->lineAt(index);
        line.draw(&painter, QPointF(at.x(), at.y() - line.y()));
    };
    const auto drawAll = [&](const QTextLayout *layout, QPointF at) {
        for (int i = 0; i < layout->lineCount(); ++i)
            drawText(layout, i, QPointF(at.x(), at.y() + layout->lineAt(i).y()));
    };
    for (int i = 0; i < count; ++i) {
        if (i > 0)
            writer.newPage();
        painter.setPen(ink);
        drawAll(headLeft, QPointF(0, 0));
        drawAll(headRight, QPointF(width * 0.62, 0));
        painter.setPen(rule);
        painter.drawLine(QPointF(0, headHeight + gap * 0.5), QPointF(width, headHeight + gap * 0.5));
        for (const Op &op : pages[i]) {
            const QPointF at = op.at + QPointF(0, top);
            if (op.kind == Op::Ground) {
                painter.fillRect(QRectF(at, op.to + QPointF(0, top)), QColor(0xee, 0xee, 0xee));
            } else if (op.kind == Op::Rule) {
                painter.setPen(rule);
                painter.drawLine(at, op.to + QPointF(0, top));
            } else {
                painter.setPen(ink);
                drawText(op.layout, op.index, at);
            }
        }
        const qreal foot = page.height() - footHeight;
        painter.setPen(rule);
        painter.drawLine(QPointF(0, foot - gap * 0.5), QPointF(width, foot - gap * 0.5));
        painter.setPen(ink);
        drawAll(footLeft, QPointF(0, foot));
        drawAll(texts.lay(QStringLiteral("page %1 of %2").arg(i + 1).arg(count), f.edge, width * 0.22, Qt::AlignRight), QPointF(width * 0.78, foot));
    }
    if (!painter.end()) {
        error = QStringLiteral("%1 cannot be drawn on").arg(path);
        file.cancelWriting();
        return -1;
    }
    if (!file.commit()) {
        error = QStringLiteral("%1 cannot be written: %2").arg(path, file.errorString());
        return -1;
    }
    return count;
}

QString oficina_documents()
{
    const QString documents = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
    if (!documents.isEmpty() && QDir(documents).exists())
        return documents;
    return QDir::homePath();
}
