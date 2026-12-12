//! The store's explorer (C-262): the project's store read through portal's client (C-095) over the
//! window's one membership of the project's instance (C-254, [`link`]): its tables and views
//! listed, a table or a query paged into a grid the Store pane draws, and what the grid shows from
//! exported as CSV (the model's [`crate::explorer`]). Nothing is written to the store.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QStringList, QUrl, QVariant};
use serde_json::Value;
use veredas_portal::peer::{PeerColumn, SqlQuery, TablePage};

use super::link::{self, Link};
use crate::explorer::{Ask, Cell, EXPORT_PAGE, PAGE, csv_header, csv_line, page_said, table_said, time_column, times};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(QString, status)]
        #[qproperty(QString, refusal)]
        #[qproperty(QStringList, tables)]
        #[qproperty(QStringList, table_names, cxx_name = "tableNames")]
        #[qproperty(QStringList, columns)]
        #[qproperty(QString, shown)]
        #[qproperty(QString, page_said, cxx_name = "pageSaid")]
        #[qproperty(bool, has_next, cxx_name = "hasNext")]
        #[qproperty(bool, has_previous, cxx_name = "hasPrevious")]
        #[qproperty(bool, busy)]
        #[qproperty(bool, exporting)]
        #[qproperty(QString, exported)]
        type StoreExplorer = super::StoreExplorerRust;

        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &StoreExplorer, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &StoreExplorer, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &StoreExplorer) -> QHash_i32_QByteArray;
        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut StoreExplorer>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut StoreExplorer>);

        /// Join the portal instance of the project in `folder` (starting it when none runs) and
        /// list its store's tables and views; again, to read the list anew.
        #[qinvokable]
        fn read(self: Pin<&mut StoreExplorer>, folder: &QString) -> bool;
        /// Show the table or view named `name`, its first page, newest first.
        #[qinvokable]
        #[cxx_name = "showTable"]
        fn show_table(self: Pin<&mut StoreExplorer>, name: &QString);
        /// Run `sql`, one SELECT, through portal's read-only route: its first page.
        #[qinvokable]
        #[cxx_name = "runQuery"]
        fn run_query(self: Pin<&mut StoreExplorer>, sql: &QString);
        /// The next or the previous page of what the grid shows.
        #[qinvokable]
        fn next(self: Pin<&mut StoreExplorer>);
        #[qinvokable]
        fn previous(self: Pin<&mut StoreExplorer>);
        /// Every row of what the grid shows from, written as CSV to the local file `target` (a save
        /// dialog's answer).
        #[qinvokable]
        #[cxx_name = "exportTo"]
        fn export_to(self: Pin<&mut StoreExplorer>, target: &QUrl) -> bool;
    }

    impl cxx_qt::Threading for StoreExplorer {}
}

const CELLS: i32 = 256;
const NULLS: i32 = 257;

/// What the grid shows from.
#[derive(Clone, Debug, PartialEq)]
enum Source {
    Table(String),
    Query(String),
}

/// A page portal answered.
struct Answer {
    columns: Vec<PeerColumn>,
    rows: Vec<Vec<Cell>>,
    /// Each row's time, by the column portal orders a table by; none where no time orders the
    /// rows (a query's, a table's of no time column or of one holding no integer).
    times: Option<Vec<Option<i64>>>,
    total: Option<u64>,
    more: bool,
}

#[derive(Default)]
pub struct StoreExplorerRust {
    folder: PathBuf,
    source: Option<Source>,
    page: usize,
    rows: Vec<Vec<Cell>>,
    /// The page asked last: an answer to an earlier one is dropped.
    asked: u64,
    status: QString,
    refusal: QString,
    tables: QStringList,
    table_names: QStringList,
    columns: QStringList,
    shown: QString,
    page_said: QString,
    has_next: bool,
    has_previous: bool,
    busy: bool,
    exporting: bool,
    exported: QString,
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

fn count(n: impl TryInto<i32>) -> i32 {
    n.try_into().unwrap_or(i32::MAX)
}

fn cells(rows: Vec<Vec<Value>>) -> Vec<Vec<Cell>> {
    rows.iter().map(|r| r.iter().map(Cell::of).collect()).collect()
}

/// The membership held for `folder`'s project, or a new one (starting the instance when none runs).
async fn joined(folder: &Path) -> Result<Arc<Link>, String> {
    let project = link::project_in(folder)?;
    match link::join(&project, false, || true).await {
        Ok(Some(l)) => Ok(l),
        Ok(None) => Err("cannot join the portal instance".to_string()),
        Err(e) => Err(format!("cannot join the portal instance: {e}")),
    }
}

/// The page of `source` that `ask` names, `limit` rows long at most: a table's rows up to a time
/// when it names one (an export reads a table from the time of the last row it read on, so rows
/// arriving meanwhile shift no page); a query's by offset, the time unasked.
async fn page_of(link: &Link, source: &Source, ask: Ask, limit: usize) -> Result<Answer, String> {
    match source {
        Source::Table(name) => {
            // Past the rows that have a time, counted now: those a bound by time holds.
            let timed = if matches!(ask, Ask::Untimed { .. }) {
                let p = link.client.table_page(&TablePage { table: name, from_ms: None, to_ms: Some(i64::MAX), limit: Some(1), offset: Some(0) }).await.map_err(|e| e.to_string())?;
                usize::try_from(p.total).unwrap_or(usize::MAX)
            } else {
                0
            };
            let (offset, to_ms) = ask.page(timed);
            let p = link.client.table_page(&TablePage { table: name, from_ms: None, to_ms, limit: Some(limit), offset: Some(offset) }).await.map_err(|e| e.to_string())?;
            let times = times(&p.rows, time_column(&p.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>()));
            Ok(Answer { columns: p.columns, rows: cells(p.rows), times, total: Some(p.total), more: p.truncated })
        }
        Source::Query(sql) => {
            let (offset, _) = ask.page(0);
            let r = link.client.sql(&SqlQuery { sql, limit: Some(limit), offset: Some(offset), time_limit_ms: None }).await.map_err(|e| e.to_string())?;
            Ok(Answer { columns: r.columns, rows: cells(r.rows), times: None, total: None, more: r.truncated })
        }
    }
}

impl qobject::StoreExplorer {
    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        count(self.rows.len())
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(row) = usize::try_from(index.row()).ok().and_then(|r| self.rows.get(r)) else {
            return QVariant::default();
        };
        match role {
            CELLS => QVariant::from(&qs(&serde_json::to_string(&row.iter().map(Cell::drawn).collect::<Vec<_>>()).unwrap_or_default())),
            NULLS => QVariant::from(&qs(&serde_json::to_string(&row.iter().map(Cell::is_null).collect::<Vec<_>>()).unwrap_or_default())),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        roles.insert(CELLS, QByteArray::from("cells"));
        roles.insert(NULLS, QByteArray::from("nulls"));
        roles
    }

    fn read(mut self: Pin<&mut Self>, folder: &QString) -> bool {
        let folder = PathBuf::from(folder.to_string());
        let runtime = match link::runtime() {
            Ok(r) => r,
            Err(why) => {
                self.as_mut().set_status(qs(&why));
                return false;
            }
        };
        self.as_mut().rust_mut().folder = folder.clone();
        self.as_mut().set_busy(true);
        self.as_mut().set_status(qs("reading the store's tables"));
        let thread = self.qt_thread();
        runtime.spawn(async move {
            let listed = async {
                let link = joined(&folder).await?;
                link.client.tables().await.map_err(|e| e.to_string())
            }
            .await;
            let _ = thread.queue(move |mut s| {
                s.as_mut().set_busy(false);
                match listed {
                    Ok(tables) => {
                        let said: QStringList = tables.iter().map(|t| qs(&table_said(&t.name, &t.kind, t.columns.len(), t.rows))).collect();
                        let names: QStringList = tables.iter().map(|t| qs(&t.name)).collect();
                        let words = if tables.is_empty() { "the store holds no table yet".to_string() } else { format!("{} tables and views", tables.len()) };
                        s.as_mut().set_tables(said);
                        s.as_mut().set_table_names(names);
                        s.as_mut().set_status(qs(&words));
                    }
                    Err(why) => s.as_mut().set_status(qs(&why)),
                }
            });
        });
        true
    }

    fn show_table(self: Pin<&mut Self>, name: &QString) {
        self.ask(Source::Table(name.to_string()), 0);
    }

    fn run_query(self: Pin<&mut Self>, sql: &QString) {
        self.ask(Source::Query(sql.to_string()), 0);
    }

    fn next(self: Pin<&mut Self>) {
        if let (Some(source), true) = (self.source.clone(), self.has_next) {
            let page = self.page + 1;
            self.ask(source, page);
        }
    }

    fn previous(self: Pin<&mut Self>) {
        if let (Some(source), true) = (self.source.clone(), self.page > 0) {
            let page = self.page - 1;
            self.ask(source, page);
        }
    }

    /// Ask portal for page `page` of `source`; the grid shows it when it comes, unless another page
    /// was asked meanwhile.
    fn ask(mut self: Pin<&mut Self>, source: Source, page: usize) {
        let runtime = match link::runtime() {
            Ok(r) => r,
            Err(why) => {
                self.as_mut().set_status(qs(&why));
                return;
            }
        };
        let asked = self.asked + 1;
        self.as_mut().rust_mut().asked = asked;
        self.as_mut().set_busy(true);
        let folder = self.folder.clone();
        let thread = self.qt_thread();
        runtime.spawn(async move {
            let answer = async {
                let link = joined(&folder).await?;
                page_of(&link, &source, Ask::From(page * PAGE), PAGE).await
            }
            .await;
            let _ = thread.queue(move |s| s.answered(asked, source, page, answer));
        });
    }

    fn answered(mut self: Pin<&mut Self>, asked: u64, source: Source, page: usize, answer: Result<Answer, String>) {
        if asked != self.asked {
            return;
        }
        self.as_mut().set_busy(false);
        let answer = match answer {
            Ok(a) => a,
            Err(why) => {
                // Refused (a query that is not one SELECT, a table that is gone): said, the grid
                // as it was, until the next answer.
                self.as_mut().set_refusal(qs(&why));
                return;
            }
        };
        self.as_mut().set_refusal(QString::default());
        let shown = match &source {
            Source::Table(name) => format!("table {name}"),
            Source::Query(_) => "the query".to_string(),
        };
        let columns: QStringList = answer.columns.iter().map(|c| qs(&format!("{}: {}", c.name, c.ty))).collect();
        let said = page_said(page * PAGE, answer.rows.len(), answer.total, answer.more);
        // SAFETY: the rows change whole between the two calls.
        unsafe { self.as_mut().begin_reset_model() };
        self.as_mut().rust_mut().rows = answer.rows;
        self.as_mut().rust_mut().source = Some(source);
        self.as_mut().rust_mut().page = page;
        unsafe { self.as_mut().end_reset_model() };
        self.as_mut().set_columns(columns);
        self.as_mut().set_shown(qs(&shown));
        self.as_mut().set_page_said(qs(&said));
        self.as_mut().set_has_next(answer.more);
        self.as_mut().set_has_previous(page > 0);
    }

    fn export_to(mut self: Pin<&mut Self>, target: &QUrl) -> bool {
        let Some(source) = self.source.clone() else {
            self.as_mut().set_exported(qs("nothing shown to export"));
            return false;
        };
        let runtime = match link::runtime() {
            Ok(r) => r,
            Err(why) => {
                self.as_mut().set_exported(qs(&why));
                return false;
            }
        };
        let Some(path) = target.to_local_file().map(|p| PathBuf::from(p.to_string())).filter(|p| !p.as_os_str().is_empty()) else {
            self.as_mut().set_exported(qs("not a file of this machine"));
            return false;
        };
        let folder = self.folder.clone();
        self.as_mut().set_exporting(true);
        self.as_mut().set_exported(qs(&format!("exporting to {}", path.display())));
        let thread = self.qt_thread();
        runtime.spawn(async move {
            let written = export(&folder, &source, &path).await;
            let words = match written {
                Ok(n) => format!("{n} {} written to {}", if n == 1 { "row" } else { "rows" }, path.display()),
                Err(why) => format!("not exported to {}: {why}", path.display()),
            };
            let _ = thread.queue(move |mut s| {
                s.as_mut().set_exporting(false);
                s.as_mut().set_exported(qs(&words));
            });
        });
        true
    }
}

/// Every row of `source` written as CSV to `path`, read from portal a page of [`EXPORT_PAGE`] at a
/// time (a table newest first from its newest row when the export begins, each page from the time
/// of the last row read on, then its rows of no time, [`Ask`]; a query by offset, run again page by
/// page); the rows written.
/// The file is written beside its place and moved over it once whole, so a failed export leaves no
/// half file where the person asked for one.
async fn export(folder: &Path, source: &Source, path: &Path) -> Result<usize, String> {
    let link = joined(folder).await?;
    let partial = path.with_extension("csv.part");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&partial).map_err(|e| format!("{}: {e}", partial.display()))?);
    let mut written = 0usize;
    let mut ask = match source {
        Source::Table(_) => Ask::Newest,
        Source::Query(_) => Ask::From(0),
    };
    let result: Result<(), String> = async {
        let mut headed = false;
        loop {
            let page = page_of(&link, source, ask, EXPORT_PAGE).await?;
            if !headed {
                let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
                out.write_all(csv_header(&names).as_bytes()).map_err(|e| e.to_string())?;
                headed = true;
            }
            let times = page.times.as_deref();
            for (i, row) in page.rows.iter().enumerate() {
                if ask.writes(times.and_then(|t| t.get(i).copied().flatten())) {
                    out.write_all(csv_line(row).as_bytes()).map_err(|e| e.to_string())?;
                    written += 1;
                }
            }
            if !page.more || page.rows.is_empty() {
                match ask.at_end() {
                    Some(next) => ask = next,
                    None => return Ok(()),
                }
                continue;
            }
            ask = ask.after(times, page.rows.len(), written);
        }
    }
    .await;
    let finished = result.and_then(|()| out.flush().map_err(|e| e.to_string())).and_then(|()| std::fs::rename(&partial, path).map_err(|e| e.to_string()));
    if let Err(why) = finished {
        let _ = std::fs::remove_file(&partial);
        return Err(why);
    }
    Ok(written)
}
