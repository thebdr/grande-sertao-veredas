// A kept run's record drawn as a document (C-259): what the model says the document holds
// (`veredas_oficina::record::document`, a JSON object of blocks) laid out by Qt's text document and
// written by Qt's own PDF writer, PDF/A-1b, on A4 pages with the record's name, its verdict and its
// standing at each page's head and its folder and the page's number at its foot. Both are QtGui's,
// which the window already loads: the release ships nothing more for it. Every text is inserted as
// its characters, never read as markup (the review's entry 34).
#include "veredas-oficina/cpp/shell.h"

#include <QAbstractTextDocumentLayout>
#include <QColor>
#include <QDir>
#include <QFont>
#include <QFontDatabase>
#include <QFontMetricsF>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QList>
#include <QMarginsF>
#include <QPageLayout>
#include <QPageSize>
#include <QPainter>
#include <QPalette>
#include <QPdfWriter>
#include <QPen>
#include <QSaveFile>
#include <QStandardPaths>
#include <QString>
#include <QTextBlock>
#include <QTextBlockFormat>
#include <QTextCharFormat>
#include <QTextCursor>
#include <QTextDocument>
#include <QTextLayout>
#include <QTextLength>
#include <QTextOption>
#include <QTextTable>
#include <QTextTableCell>
#include <QTextTableFormat>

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

// A heading's block property: it stays on the page of what follows it.
constexpr int KeepWithNext = QTextFormat::UserProperty + 1;

QTextCharFormat inFont(const QFont &font)
{
    QTextCharFormat c;
    c.setFont(font);
    c.setForeground(Qt::black);
    return c;
}

// Builds the text document block by block. Lengths are given in points: a text document's
// margins, paddings and borders are logical pixels, Qt's 96 to the inch, which its layout scales to
// the device it lays out for (the writer's 1200 to the inch), so a point is 96/72 of them.
class Builder
{
public:
    Builder(QTextDocument &text, const Fonts &fonts, qreal pt)
        : m_cursor(&text)
        , m_fonts(fonts)
        , m_pt(pt)
    {
    }

    // A paragraph in `font`, `above` and `below` points around it, its text as characters; a
    // heading kept on the page of what follows it.
    void paragraph(const QString &text, const QFont &font, qreal above, qreal below, bool heading = false)
    {
        QTextBlockFormat block;
        block.setTopMargin(above * m_pt);
        block.setBottomMargin(below * m_pt);
        if (heading)
            block.setProperty(KeepWithNext, true);
        // The document's first block, or the one Qt leaves after a table, taken as it is.
        if (m_reuse) {
            m_cursor.setBlockFormat(block);
            m_cursor.setBlockCharFormat(inFont(font));
            m_reuse = false;
        } else {
            m_cursor.insertBlock(block, inFont(font));
        }
        m_cursor.insertText(text, inFont(font));
    }

    // A table: its head on a grey ground repeated on each page it runs onto, its rows, each
    // column's share of the width when `widths` names one per column, borders when `ruled`.
    void table(const QJsonArray &head, const QJsonArray &rows, const QJsonArray &widths, bool small, bool ruled)
    {
        const int columns = int(head.size());
        if (columns == 0)
            return;
        QTextTableFormat format;
        format.setHeaderRowCount(ruled ? 1 : 0);
        format.setBorderCollapse(true);
        format.setBorder(ruled ? 0.5 * m_pt : 0);
        format.setBorderStyle(ruled ? QTextFrameFormat::BorderStyle_Solid : QTextFrameFormat::BorderStyle_None);
        format.setBorderBrush(QColor(0x88, 0x88, 0x88));
        format.setCellPadding(2 * m_pt);
        format.setCellSpacing(0);
        format.setTopMargin(3 * m_pt);
        format.setBottomMargin(3 * m_pt);
        format.setWidth(QTextLength(QTextLength::PercentageLength, 100));
        if (widths.size() == columns) {
            QList<QTextLength> constraints;
            for (const QJsonValue &w : widths)
                constraints << QTextLength(QTextLength::PercentageLength, w.toDouble());
            format.setColumnWidthConstraints(constraints);
        }
        const int rowsAbove = ruled ? 1 : 0;
        QTextTable *table = m_cursor.insertTable(int(rows.size()) + rowsAbove, columns, format);
        const QFont &cellFont = small ? m_fonts.small : m_fonts.body;
        const QFont &headFont = small ? m_fonts.smallBold : m_fonts.bold;
        if (ruled) {
            for (int c = 0; c < columns; ++c) {
                QTextTableCell cell = table->cellAt(0, c);
                QTextCharFormat ground = cell.format();
                ground.setBackground(QColor(0xee, 0xee, 0xee));
                cell.setFormat(ground);
                cell.firstCursorPosition().insertText(head[c].toString(), inFont(headFont));
            }
        }
        for (int r = 0; r < rows.size(); ++r) {
            const QJsonArray row = rows[r].toArray();
            for (int c = 0; c < columns && c < row.size(); ++c) {
                // A table of fields names each in bold, its value as the body's.
                const QFont &font = (!ruled && c == 0) ? m_fonts.bold : cellFont;
                table->cellAt(r + rowsAbove, c).firstCursorPosition().insertText(row[c].toString(), inFont(font));
            }
        }
        m_cursor.movePosition(QTextCursor::End);
        m_reuse = true;
    }

private:
    QTextCursor m_cursor;
    const Fonts &m_fonts;
    qreal m_pt;
    bool m_reuse = true;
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
    // A point in the writer's pixels (the head's and foot's rules, drawn by the painter), and in the
    // text document's logical ones.
    const qreal pt = writer.resolution() / 72.0;
    const qreal logicalPt = 96.0 / 72.0;
    const Fonts f = fonts();

    QTextDocument text;
    text.documentLayout()->setPaintDevice(&writer);
    text.setDefaultFont(f.body);
    text.setDocumentMargin(0);
    QTextOption option = text.defaultTextOption();
    // A long word or a line of code wraps where it must rather than run off the page.
    option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
    option.setTabStopDistance(QFontMetricsF(f.mono, &writer).horizontalAdvance(QLatin1Char(' ')) * 4);
    text.setDefaultTextOption(option);

    Builder build(text, f, logicalPt);
    const QJsonArray blocks = d.value(QStringLiteral("blocks")).toArray();
    for (const QJsonValue &value : blocks) {
        const QJsonObject b = value.toObject();
        const QString kind = b.value(QStringLiteral("kind")).toString();
        const QString words = b.value(QStringLiteral("text")).toString();
        if (kind == QLatin1String("title"))
            build.paragraph(words, f.title, 0, 2);
        else if (kind == QLatin1String("subtitle"))
            build.paragraph(words, f.subtitle, 0, 8);
        else if (kind == QLatin1String("heading"))
            build.paragraph(words, f.heading, 12, 3, true);
        else if (kind == QLatin1String("subheading"))
            build.paragraph(words, f.subheading, 8, 2, true);
        else if (kind == QLatin1String("para"))
            build.paragraph(words, f.body, 2, 2);
        else if (kind == QLatin1String("code"))
            build.paragraph(words, f.mono, 2, 2);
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

    const QRectF page = writer.pageLayout().paintRectPixels(writer.resolution());
    const qreal width = page.width();
    const QFontMetricsF edge(f.edge, &writer);
    // A band at the head and at the foot of each page, the record's text between them.
    const qreal band = edge.height() * 2.4;
    const qreal height = page.height() - 2 * band;
    text.setPageSize(QSizeF(width, height));
    // Page breaks, decided on a finished layout (Qt lays a document out lazily, and a block
    // changed after it began is laid out again only from where it is asked for): a block of the
    // page's own text whose first line the layout moved to the next page (its top margin left at
    // this page's foot) begins on that page, a page break before it, so it is drawn where its line
    // is and on no page above (where its text would be cut out of sight but kept in the file, for
    // a search to find); a heading whose next block begins on a later page goes with it, taking
    // the break from that block when it had one. A break is only ever added, or moved to an
    // earlier block, so the passes end.
    QAbstractTextDocumentLayout *layout = text.documentLayout();
    const auto laidOutFrom = [&](int position) {
        text.markContentsDirty(position, text.characterCount() - position);
        text.pageCount();
    };
    const auto firstLine = [&](const QTextBlock &block) -> qreal {
        const QTextLayout *lines = block.layout();
        if (!lines || lines->lineCount() == 0)
            return -1;
        return layout->blockBoundingRect(block).top() + lines->lineAt(0).y();
    };
    const auto broken = [](const QTextBlock &block) {
        return bool(block.blockFormat().pageBreakPolicy() & QTextFormat::PageBreak_AlwaysBefore);
    };
    const auto setBreak = [](const QTextBlock &block, bool on) {
        QTextBlockFormat format = block.blockFormat();
        format.setPageBreakPolicy(on ? QTextFormat::PageBreak_AlwaysBefore : QTextFormat::PageBreak_Auto);
        QTextCursor(block).setBlockFormat(format);
    };
    laidOutFrom(0);
    for (int changed = 0; changed >= 0;) {
        changed = -1;
        for (QTextBlock block = text.begin(); block.isValid(); block = block.next()) {
            if (QTextCursor(block).currentTable() || broken(block))
                continue;
            const QTextLayout *lines = block.layout();
            if (lines && lines->lineCount() > 0 && lines->lineAt(0).y() > 0.5) {
                setBreak(block, true);
                changed = block.position();
                break;
            }
            const QTextBlock next = block.next();
            if (!block.blockFormat().boolProperty(KeepWithNext) || !next.isValid())
                continue;
            const qreal own = firstLine(block), after = firstLine(next);
            if (own >= 0 && after >= 0 && int(after / height) > int(own / height)) {
                setBreak(block, true);
                if (!QTextCursor(next).currentTable() && broken(next))
                    setBreak(next, false);
                changed = block.position();
                break;
            }
        }
        if (changed >= 0)
            laidOutFrom(changed);
    }
    const int pages = text.pageCount();

    QPainter painter;
    if (!painter.begin(&writer)) {
        error = QStringLiteral("%1 cannot be drawn on").arg(path);
        file.cancelWriting();
        return -1;
    }
    const QJsonArray header = d.value(QStringLiteral("header")).toArray();
    const QString left = header.size() > 0 ? header[0].toString() : QString();
    const QString right = header.size() > 1 ? header[1].toString() : QString();
    const QString footer = d.value(QStringLiteral("footer")).toString();
    QPen rule(QColor(0x88, 0x88, 0x88));
    rule.setWidthF(0.5 * pt);
    for (int i = 0; i < pages; ++i) {
        if (i > 0)
            writer.newPage();
        painter.setFont(f.edge);
        painter.setPen(Qt::black);
        const QString l = edge.elidedText(left, Qt::ElideRight, width * 0.6);
        const QString r = edge.elidedText(right, Qt::ElideRight, width * 0.38);
        painter.drawText(QPointF(0, edge.ascent()), l);
        painter.drawText(QPointF(width - edge.horizontalAdvance(r), edge.ascent()), r);
        painter.setPen(rule);
        painter.drawLine(QPointF(0, edge.height() * 1.4), QPointF(width, edge.height() * 1.4));

        painter.save();
        painter.translate(0, band - i * height);
        QAbstractTextDocumentLayout::PaintContext context;
        context.clip = QRectF(0, i * height, width, height);
        context.palette.setColor(QPalette::Text, Qt::black);
        // The layout draws every block the page's rectangle meets, whole: one moved to the next
        // page by its margin would show at this one's foot too, so the painter is cut to it.
        painter.setClipRect(context.clip);
        text.documentLayout()->draw(&painter, context);
        painter.restore();

        // The foot: a rule, then the record's folder and the page's number on the last line.
        const qreal bottom = page.height();
        painter.setPen(rule);
        painter.drawLine(QPointF(0, bottom - edge.height() * 1.4), QPointF(width, bottom - edge.height() * 1.4));
        painter.setPen(Qt::black);
        const QString number = QStringLiteral("page %1 of %2").arg(i + 1).arg(pages);
        painter.drawText(QPointF(0, bottom - edge.descent()), edge.elidedText(footer, Qt::ElideMiddle, width * 0.8));
        painter.drawText(QPointF(width - edge.horizontalAdvance(number), bottom - edge.descent()), number);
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
    return pages;
}

QString oficina_documents()
{
    const QString documents = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
    if (!documents.isEmpty() && QDir(documents).exists())
        return documents;
    return QDir::homePath();
}
