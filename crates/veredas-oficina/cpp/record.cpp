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
#include <QQuickItem>
#include <QQuickWindow>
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
    // ends one; a line feed ending the text opens no line after it) laid out to `width`, one under
    // the other; an empty text one empty line.
    std::vector<Placed> lines(const QString &text, const QFont &font, qreal width)
    {
        std::vector<Placed> out;
        qreal y = 0;
        QStringList parts = text.split(QLatin1Char('\n'));
        if (parts.size() > 1 && parts.last().isEmpty())
            parts.removeLast();
        for (QString part : parts) {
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

// Whether a laid-out line draws nothing (no character, or blanks alone).
bool blank(const Placed &p)
{
    const QTextLine line = p.layout->lineAt(p.index);
    return p.layout->text().mid(line.textStart(), line.textLength()).trimmed().isEmpty();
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

// A table's row: its cells' lines, the columns' edges, the cells' padding, whether it is the
// table's head (on a grey ground) and whether the table is ruled.
struct Row
{
    std::vector<std::vector<Placed>> cells;
    std::vector<qreal> x;
    qreal pad;
    bool head;
    bool ruled;

    // The lines of each cell from `from` that fit in `room` (each cell's to its first that does
    // not; a cell with none left takes none), and the piece's height. With `force`, at least one
    // line of each cell left, whatever the room.
    qreal piece(const std::vector<size_t> &from, qreal room, bool force, std::vector<size_t> &to) const
    {
        to = from;
        qreal height = 0;
        bool any = false;
        for (size_t c = 0; c < cells.size(); ++c) {
            const auto &lines = cells[c];
            if (from[c] >= lines.size())
                continue;
            const qreal base = lines[from[c]].y;
            while (to[c] < lines.size() && lines[to[c]].y + lines[to[c]].height - base + 2 * pad <= room)
                ++to[c];
            if (to[c] == from[c] && force)
                to[c] = from[c] + 1;
            if (to[c] > from[c]) {
                any = true;
                height = std::max(height, lines[to[c] - 1].y + lines[to[c] - 1].height - base);
            }
        }
        return any ? height + 2 * pad : 0;
    }

    bool done(const std::vector<size_t> &next) const
    {
        for (size_t c = 0; c < cells.size(); ++c)
            if (next[c] < cells[c].size())
                return false;
        return true;
    }

    // The lines of each cell from `from` to `to`, drawn at `y` as a piece `h` high.
    void draw(Page &page, qreal y, const std::vector<size_t> &from, const std::vector<size_t> &to, qreal h) const
    {
        if (head)
            page.push_back({Op::Ground, nullptr, 0, QPointF(0, y), QPointF(x.back(), y + h)});
        for (size_t c = 0; c < cells.size(); ++c) {
            if (from[c] >= to[c])
                continue;
            const qreal base = cells[c][from[c]].y;
            for (size_t k = from[c]; k < to[c]; ++k)
                page.push_back({Op::Line, cells[c][k].layout, cells[c][k].index, QPointF(x[c] + pad, y + pad + cells[c][k].y - base), {}});
        }
        if (ruled) {
            page.push_back({Op::Rule, nullptr, 0, QPointF(0, y), QPointF(x.back(), y)});
            page.push_back({Op::Rule, nullptr, 0, QPointF(0, y + h), QPointF(x.back(), y + h)});
            for (qreal at : x)
                page.push_back({Op::Rule, nullptr, 0, QPointF(at, y), QPointF(at, y + h)});
        }
    }
};

// An indivisible piece of the document's text (a line), or a table's row (cut where a page ends):
// the space before it (none at a page's top), its height, the least of it a page must hold (a
// row's first lines when the row is taller than a page), whether it stays on the page of the piece
// after it (a heading, a table's head), whether it draws nothing (a blank line, which never begins
// a page), and the table whose row it is (that table's head drawn again at the top of a page).
struct Unit
{
    qreal above = 0;
    qreal height = 0;
    qreal least = 0;
    // Its first lines alone: what a page must hold of it at the end of a chain that fits on no page
    // whole (its height for a line of text).
    qreal first = 0;
    bool keep = false;
    bool blank = false;
    int table = -1;
    bool head = false;
    const QTextLayout *layout = nullptr;
    int index = 0;
    std::shared_ptr<const Row> row;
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
            u.height = u.least = u.first = p.height;
            u.keep = heading;
            u.blank = blank(p);
            u.layout = p.layout;
            u.index = p.index;
            units.push_back(std::move(u));
            first = false;
        }
        m_below = below * m_pt;
    }

    // A table: its head on a grey ground (when `ruled`; a table of fields has none, its names in
    // bold), drawn again at the top of each page it runs onto, then its rows, each cut where a page
    // ends when it does not fit whole. Each column takes its share of the width when `widths` names
    // one per column, else what its widest text asks, in a smaller type when the table is wider
    // than the page (5.5 points at the least); still wider, the table is drawn in groups of columns
    // that fit, each said.
    // A group of a wider table's columns is drawn in that table's type (`type`, its cells' and its
    // head's) and never grouped again.
    void table(const QJsonArray &head, const QJsonArray &rows, const QJsonArray &widths, bool small, bool ruled, const std::pair<QFont, QFont> *type = nullptr)
    {
        const int columns = int(head.size());
        if (columns == 0)
            return;
        const qreal pad = 2 * m_pt;
        QFont cellFont = type ? type->first : (small ? m_fonts.small : m_fonts.body);
        QFont headFont = type ? type->second : (small ? m_fonts.smallBold : m_fonts.bold);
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
            if (total > m_width && !type) {
                const qreal padding = columns * 2 * pad;
                const qreal scale = std::clamp((m_width - padding) / std::max<qreal>(total - padding, 1), 5.5 / cellFont.pointSizeF(), 1.0);
                cellFont.setPointSizeF(cellFont.pointSizeF() * scale);
                headFont.setPointSizeF(headFont.pointSizeF() * scale);
                measure();
            }
            // Still wider than the page at the smallest type: the table goes in groups of
            // columns that each fit, every group after the first beside the table's first
            // column (the time, for an evidence), each said, so every value stays whole on its
            // line (one wider than the page alone wraps).
            if (total > m_width && columns > 1 && !type) {
                // Each group the first column and as many after it as fit (one at least).
                std::vector<std::vector<int>> groups(1, std::vector<int>{0});
                qreal used = asks[0];
                for (int c = 1; c < columns; ++c) {
                    if (groups.back().size() > 1 && used + asks[c] > m_width) {
                        groups.push_back({0});
                        used = asks[0];
                    }
                    groups.back().push_back(c);
                    used += asks[c];
                }
                // One group alone (a value wider than the page beside the first): no groups, the
                // columns sharing the width below.
                for (size_t k = 0; groups.size() > 1 && k < groups.size(); ++k) {
                    const std::vector<int> &g = groups[k];
                    const QString words = k == 0
                        ? QStringLiteral("Columns 1 to %1 of its %2:").arg(g.back() + 1).arg(columns)
                        : QStringLiteral("Columns %1 to %2 of its %3, beside its first:").arg(g[1] + 1).arg(g.back() + 1).arg(columns);
                    paragraph(words, small ? m_fonts.small : m_fonts.body, 3, 0, true);
                    QJsonArray part, partRows;
                    for (int c : g)
                        part.append(head[c]);
                    for (const QJsonValue &r : rows) {
                        const QJsonArray row = r.toArray();
                        QJsonArray cells;
                        for (int c : g)
                            cells.append(c < row.size() ? row[c] : QJsonValue(QString()));
                        partRows.append(cells);
                    }
                    const std::pair<QFont, QFont> groupType(cellFont, headFont);
                    table(part, partRows, QJsonArray(), small, ruled, &groupType);
                }
                if (groups.size() > 1)
                    return;
            }
            if (total <= m_width) {
                for (int c = 0; c < columns; ++c)
                    w[c] = asks[c] * m_width / total;
            } else {
                // A column asking less than an even share takes what it asks; the others share
                // the rest (one column, or the first beside one wider than the page).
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
            auto r = std::make_shared<Row>();
            r->cells.resize(columns);
            // A field's value marked `mono` (the report's SHA-256) in the fixed-width type.
            const bool mono = !ruled && texts.size() > columns && texts[columns].toString() == QLatin1String("mono");
            for (int c = 0; c < columns; ++c)
                r->cells[c] = m_texts.lines(c < texts.size() ? texts[c].toString() : QString(), mono && c == columns - 1 ? m_fonts.mono : fontOf(isHead, c), w[c] - 2 * pad);
            r->x = x;
            r->pad = pad;
            r->head = isHead;
            r->ruled = ruled;
            const std::vector<size_t> none(columns, 0);
            std::vector<size_t> all;
            Unit u;
            u.above = opening ? m_below + 3 * m_pt : 0;
            opening = false;
            u.height = r->piece(none, 1e12, true, all);
            // A row a fresh page cannot hold whole (below its table's head) asks of a page its
            // first lines alone; a row it can, the whole row.
            std::vector<size_t> first;
            // A head is never cut: all of it is its first lines.
            u.first = isHead ? u.height : r->piece(none, 0, true, first);
            u.least = u.height <= m_body - headHeight ? u.height : u.first;
            u.keep = isHead;
            u.table = ruled ? table : -1;
            u.head = isHead;
            u.row = r;
            if (isHead) {
                heads[table] = int(units.size());
                headHeight = u.height;
            }
            units.push_back(std::move(u));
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
    // The space the block before asks, added before the next.
    qreal m_below = 0;
};

// The pieces cut into pages of `body` height, each placed by one rule whether drawn or tried:
// - A line begins a new page when it does not fit below what the page holds; a blank line never
//   begins a page (it is dropped there), and one held under a heading is dropped too where it would
//   push the first line that draws after it off the page.
// - A table's row beginning a page has its table's head drawn above it. A row is drawn whole where
//   it fits, on a new page when it does not fit here and a page holds it whole, else cut between
//   its cells' lines where each page ends; a row held under its heading or head is cut there rather
//   than moved away from them (its first lines asked of the page), and a table's head is never cut.
// - A heading, or a table's head, stays on the page of what follows it: before one is drawn below
//   the top of a page, its chain (it, the pieces held to it, blank lines passed through, up to the
//   first piece that draws and keeps with nothing) is tried by the same rule: whole (its rows not
//   cut) on this page; else whole on a fresh page, the heading beginning it; else with its rows
//   cut under it here, unless that piece's first line would still land on a later page, when the
//   heading begins a new page. On a fresh page the chain is drawn as it comes (a chain taller than
//   a page cannot stay together).
// A page left with nothing is dropped.
class Paginator
{
public:
    Paginator(const std::vector<Unit> &units, const std::vector<int> &heads, qreal body)
        : m_units(units)
        , m_heads(heads)
        , m_body(body)
        , m_next(units.size() + 1, units.size())
    {
        // Each piece's next piece that draws something, found once (a run of blank lines asks it
        // of each of its lines).
        for (size_t i = units.size(); i-- > 0;)
            m_next[i] = (i + 1 < units.size() && !units[i + 1].blank) ? i + 1 : m_next[i + 1];
    }

    std::vector<Page> run()
    {
        m_pages.assign(1, Page());
        State s;
        for (size_t i = 0; i < m_units.size(); ++i) {
            const Unit &u = m_units[i];
            if (u.keep && !s.held && s.y > 0) {
                size_t end = i;
                while (end < m_units.size() && (m_units[end].keep || m_units[end].blank))
                    ++end;
                // The pages the chain's first and last drawing pieces begin on, tried from `from`.
                const auto tried = [&](State t) {
                    int first = -1, last = -1;
                    for (size_t j = i; j < m_units.size() && j <= end; ++j) {
                        const int p = place(t, j, false);
                        if (j == i)
                            first = p;
                        if (p >= 0)
                            last = p;
                    }
                    return std::make_pair(first, last);
                };
                State whole = s;
                whole.whole = true;
                const auto here = tried(whole);
                if (here.first == s.page && here.second == s.page) {
                    s.whole = true;
                } else {
                    State fresh = whole;
                    open(fresh, false);
                    fresh.whole = true;
                    const auto next = tried(fresh);
                    if (next.first == fresh.page && next.second == fresh.page) {
                        open(s, true);
                        s.whole = true;
                    } else {
                        const auto cut = tried(s);
                        if (cut.first == s.page && cut.second > cut.first)
                            open(s, true);
                    }
                }
            }
            place(s, i, true);
        }
        if (m_pages.size() > 1 && m_pages.back().empty())
            m_pages.pop_back();
        return m_pages;
    }

private:
    struct State
    {
        int page = 0;
        qreal y = 0;
        // Where the page's own text begins: below its table's head, when one was drawn at its top.
        qreal start = 0;
        // Whether the piece placed last on this page keeps with the one after it.
        bool held = false;
        // Whether the chain being placed keeps its rows whole (a row held under its heading moved
        // with it rather than cut), as the chain was tried.
        bool whole = false;
    };

    void open(State &s, bool draw)
    {
        ++s.page;
        s.y = s.start = 0;
        s.held = false;
        s.whole = false;
        if (draw)
            m_pages.emplace_back();
    }

    void headOf(State &s, int table, bool draw)
    {
        if (table < 0 || m_heads[table] < 0)
            return;
        const Row &h = *m_units[m_heads[table]].row;
        const std::vector<size_t> none(h.cells.size(), 0);
        std::vector<size_t> all;
        const qreal height = h.piece(none, 1e12, true, all);
        if (draw)
            h.draw(m_pages[s.page], s.y, none, all, height);
        s.y += height;
        s.start = s.y;
    }

    // Place piece `i`: its first drawn line's page, or -1 when it draws nothing (a blank line, or
    // a piece dropped).
    int place(State &s, size_t i, bool draw)
    {
        const Unit &u = m_units[i];
        const bool held = s.held;
        if (u.blank) {
            if (s.y == 0)
                return -1;
            qreal after = 0;
            if (held && m_next[i] < m_units.size())
                after = m_units[m_next[i]].above + (s.whole ? m_units[m_next[i]].least : m_units[m_next[i]].first);
            if (s.y + u.above + u.height + after > m_body) {
                if (!held)
                    open(s, draw);
                return -1;
            }
            s.y += u.above + u.height;
            return -1;
        }
        if (!u.row) {
            if (s.y > 0 && s.y + u.above + u.height > m_body)
                open(s, draw);
            else if (s.y > 0)
                s.y += u.above;
            if (draw)
                m_pages[s.page].push_back({Op::Line, u.layout, u.index, QPointF(0, s.y), {}});
            s.y += u.height;
            s.held = u.keep;
            if (!u.keep)
                s.whole = false;
            return s.page;
        }
        // A row: begun on this page when what is asked of it fits (its first lines when held under
        // its heading or head), else on a new page below its table's head.
        const bool cut = held && !s.whole;
        const qreal want = cut ? u.first : u.least;
        if (s.y > 0 && s.y + u.above + want > m_body)
            open(s, draw);
        if (s.y == 0) {
            if (u.table >= 0 && !u.head)
                headOf(s, u.table, draw);
        } else {
            s.y += u.above;
        }
        const Row &r = *u.row;
        if (!cut && s.y + u.height > m_body && s.y > s.start && u.least == u.height) {
            open(s, draw);
            if (!u.head)
                headOf(s, u.table, draw);
        }
        std::vector<size_t> next(r.cells.size(), 0), to;
        int first = -1;
        for (;;) {
            qreal h = r.piece(next, m_body - s.y, false, to);
            if (h == 0) {
                if (s.y > s.start) {
                    open(s, draw);
                    if (!u.head)
                        headOf(s, u.table, draw);
                    continue;
                }
                // A line taller than a page: drawn all the same.
                h = r.piece(next, m_body - s.y, true, to);
            }
            if (draw)
                r.draw(m_pages[s.page], s.y, next, to, h);
            if (first < 0)
                first = s.page;
            s.y += h;
            next = to;
            if (r.done(next))
                break;
            open(s, draw);
            if (!u.head)
                headOf(s, u.table, draw);
        }
        s.held = u.keep;
        if (!u.keep)
            s.whole = false;
        return first;
    }

    const std::vector<Unit> &m_units;
    const std::vector<int> &m_heads;
    qreal m_body;
    // Each piece's next piece that draws something (the pieces' count when none).
    std::vector<size_t> m_next;
    std::vector<Page> m_pages;
};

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
    const std::vector<Page> pages = Paginator(build.units, build.heads, body).run();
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

bool oficina_offer_file_name(QObject *item, const QString &name)
{
    auto *quick = qobject_cast<QQuickItem *>(item);
    QObject *window = quick ? quick->window() : nullptr;
    if (!window)
        return false;
    QObject *field = window->findChild<QObject *>(QStringLiteral("fileNameTextField"));
    if (!field || !field->property("visible").toBool())
        return false;
    return field->setProperty("text", name);
}

QString oficina_documents()
{
    const QString documents = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
    if (!documents.isEmpty() && QDir(documents).exists())
        return documents;
    return QDir::homePath();
}
