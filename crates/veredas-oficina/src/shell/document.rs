//! One file behind the editor's views (C-253): the model's [`Document`] as a list model whose rows
//! are the form's fields, and whose properties carry the text view's text, where a TOML text that
//! does not parse fails (`stale`: the form shows the last text that parsed), whether the file is
//! TOML (and so has a form), whether it differs from the disk, and whether the last save found the
//! disk changed.

use std::path::PathBuf;
use std::pin::Pin;

use cxx_qt::CxxQtType;
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QStringList, QVariant};

use crate::document::{Document, SaveError, Scalar, Segment, Step, ViewEdit};
use crate::form::{self, Row, Which};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
        include!(<QtCore/QObject>);
        #[cxx_name = "QObject"]
        type QtObject;
        include!("veredas-oficina/cpp/shell.h");
        /// Have the QML text edit at `edit` say where Qt makes each change of its text.
        unsafe fn oficina_watch_edits(edit: *mut QtObject) -> bool;
        /// Empty the undo stack of the QML text edit at `edit`.
        unsafe fn oficina_forget_steps(edit: *mut QtObject) -> bool;
        /// An input method's composition shown at the caret of the QML text edit at `edit`, then
        /// dropped.
        unsafe fn oficina_compose(edit: *mut QtObject, text: &QString) -> bool;
        /// An input method's commit of `text` at the caret of the QML text edit at `edit`, over the
        /// `length` characters from `start` (from the caret).
        unsafe fn oficina_commit(edit: *mut QtObject, text: &QString, start: i32, length: i32) -> bool;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(QString, path)]
        #[qproperty(QString, name)]
        #[qproperty(QString, text)]
        #[qproperty(QString, stamp)]
        #[qproperty(QString, schema)]
        #[qproperty(bool, toml)]
        #[qproperty(i32, revision)]
        #[qproperty(bool, modified)]
        #[qproperty(QString, error)]
        #[qproperty(i32, error_line, cxx_name = "errorLine")]
        #[qproperty(i32, error_column, cxx_name = "errorColumn")]
        #[qproperty(i32, error_offset, cxx_name = "errorOffset")]
        #[qproperty(bool, stale)]
        #[qproperty(bool, changed_on_disk, cxx_name = "changedOnDisk")]
        type EditorDocument = super::EditorDocumentRust;

        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &EditorDocument, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &EditorDocument, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &EditorDocument) -> QHash_i32_QByteArray;

        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut EditorDocument>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut EditorDocument>);
        #[inherit]
        fn index(self: &EditorDocument, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[qsignal]
        #[inherit]
        #[cxx_name = "dataChanged"]
        fn data_changed(self: Pin<&mut EditorDocument>, top_left: &QModelIndex, bottom_right: &QModelIndex, roles: &QList_i32);

        /// Read the file at `path`; false, with `error` set, if it does not open.
        #[qinvokable]
        fn open(self: Pin<&mut EditorDocument>, path: &QString) -> bool;
        /// The form's edit: the field at `row` takes the value its text says; a key its table
        /// lacks is added with it, at the table's end (C-258).
        #[qinvokable]
        #[cxx_name = "setField"]
        fn set_field(self: Pin<&mut EditorDocument>, row: i32, text: &QString) -> bool;
        /// The text view's edit: the whole text as the view holds it, and `edit`, where the view
        /// made the change and what it was: `[at, removed, added, kind, step]`, from `at`,
        /// `removed` UTF-16 units gone and `added` come (`at` -1 when it does not say). The change is written there; the document's own characters outside it stay
        /// where the view reads them otherwise (a no-break space as a space). A TOML text that
        /// does not parse is held, `stale` set and the error placed, the form left at the last text
        /// that parsed; false then.
        /// `kind` and `step` say what the change was to the view's undo stack: a step begun (1,
        /// a redo among them) or undone (-1), numbered `step`, or part of the step on top (0);
        /// `inserted`, the characters it wrote as Qt holds them (a block's end as U+2029).
        #[qinvokable]
        #[cxx_name = "editText"]
        fn set_text_view(self: Pin<&mut EditorDocument>, text: &QString, edit: &QList_i32, inserted: &QString) -> bool;
        /// The view's text set anew from the document: its undo stack emptied, as the document
        /// forgets the steps it kept.
        #[qinvokable]
        #[cxx_name = "forgetSteps"]
        unsafe fn forget_steps(self: Pin<&mut EditorDocument>, edit: *mut QtObject) -> bool;
        /// An input method's composition of `text` shown at the caret of the text view `edit`,
        /// then dropped, nothing written: what a person's input method does, for a test to send.
        #[qinvokable]
        unsafe fn compose(self: &EditorDocument, edit: *mut QtObject, text: &QString) -> bool;
        /// An input method's commit of `text` at the caret of the text view `edit`, written as
        /// typed, over the `length` characters from `start` (from the caret, before it when
        /// negative): what a person's input method does as their composition is done (a
        /// correction replacing the word before the caret among it), for a test.
        #[qinvokable]
        unsafe fn commit(self: &EditorDocument, edit: *mut QtObject, text: &QString, start: i32, length: i32) -> bool;
        /// Have the text view `edit` (a QML `TextEdit` declaring `editAt`, `editRemoved` and
        /// `editAdded`) say where each change of its text is made, as its text document reports
        /// it, before its `textChanged`. False if it holds no text document.
        #[qinvokable]
        unsafe fn watch(self: Pin<&mut EditorDocument>, edit: *mut QtObject) -> bool;
        /// Write the file whole over itself, unless the disk changed since it was read or saved.
        #[qinvokable]
        fn save(self: Pin<&mut EditorDocument>) -> bool;
        /// Write it whatever the disk holds now: the person's choice once a save found it changed.
        #[qinvokable]
        fn overwrite(self: Pin<&mut EditorDocument>) -> bool;
        /// Read the file again from the disk, this document's changes dropped.
        #[qinvokable]
        fn reload(self: Pin<&mut EditorDocument>) -> bool;
    }
}

const PATH: i32 = 256;
const KIND: i32 = 257;
const VALUE: i32 = 258;
const RAW: i32 = 259;
const LINE: i32 = 260;
const COMMENT: i32 = 261;
const STAMP: i32 = 262;
const HELP: i32 = 263;
const REQUIRED: i32 = 264;
const TAKES: i32 = 265;
const CHOICES: i32 = 266;
const FALLBACK: i32 = 267;
const MARKS: i32 = 268;
const MISSING: i32 = 269;
const FILLABLE: i32 = 270;
const UNFILLED: i32 = 271;

#[derive(Default)]
pub struct EditorDocumentRust {
    doc: Option<Document>,
    file: PathBuf,
    /// The form's rows: the file's values, and, with a description, the keys its tables lack.
    rows: Vec<Row>,
    path: QString,
    name: QString,
    text: QString,
    stamp: QString,
    schema: QString,
    toml: bool,
    revision: i32,
    modified: bool,
    error: QString,
    error_line: i32,
    error_column: i32,
    error_offset: i32,
    stale: bool,
    changed_on_disk: bool,
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

impl qobject::EditorDocument {
    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        i32::try_from(self.rows.len()).unwrap_or(i32::MAX)
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(r) = usize::try_from(index.row()).ok().and_then(|i| self.rows.get(i)) else { return QVariant::default() };
        let f = r.field.as_ref();
        let fill_kind = match &r.fill {
            Some(Ok((_, kind))) => kind.name(),
            _ => "",
        };
        match role {
            0 | PATH => QVariant::from(&qs(&r.path.to_string())),
            KIND => QVariant::from(&qs(f.map_or(fill_kind, |f| f.value.kind().name()))),
            VALUE => QVariant::from(&qs(&f.map(|f| f.value.to_text()).unwrap_or_default())),
            RAW => QVariant::from(&qs(f.map_or("", |f| f.raw.as_str()))),
            LINE => QVariant::from(&f.map_or(0, |f| i32::try_from(f.line).unwrap_or(i32::MAX))),
            COMMENT => QVariant::from(&qs(f.and_then(|f| f.comment.as_deref()).unwrap_or(""))),
            STAMP => QVariant::from(&f.is_some_and(|f| f.stamp)),
            HELP => QVariant::from(&qs(&r.text)),
            REQUIRED => QVariant::from(&r.required),
            TAKES => QVariant::from(&qs(&r.takes)),
            CHOICES => QVariant::from(&r.choices.iter().map(|c| qs(c)).collect::<QStringList>()),
            FALLBACK => QVariant::from(&qs(r.default.as_deref().unwrap_or(""))),
            MARKS => QVariant::from(&qs(&r.marks.join("; "))),
            MISSING => QVariant::from(&r.missing()),
            FILLABLE => QVariant::from(&matches!(r.fill, Some(Ok(_)))),
            UNFILLED => QVariant::from(&qs(match &r.fill {
                Some(Err(why)) => why.as_str(),
                _ => "",
            })),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        for (role, name) in [
            (PATH, "path"),
            (KIND, "kind"),
            (VALUE, "value"),
            (RAW, "raw"),
            (LINE, "line"),
            (COMMENT, "comment"),
            (STAMP, "stamp"),
            (HELP, "help"),
            (REQUIRED, "mandatory"),
            (TAKES, "takes"),
            (CHOICES, "choices"),
            (FALLBACK, "fallback"),
            (MARKS, "marks"),
            (MISSING, "missing"),
            (FILLABLE, "fillable"),
            (UNFILLED, "unfilled"),
        ] {
            roles.insert(role, QByteArray::from(name));
        }
        roles
    }

    fn fail(mut self: Pin<&mut Self>, why: &str) -> bool {
        self.as_mut().set_error(qs(why));
        false
    }

    /// The properties and the rows, from the document as it now stands. The rows are reset for a
    /// new file or when their keys changed, and announced as changed otherwise, so a form keeps
    /// its place.
    fn show(mut self: Pin<&mut Self>, reset: bool) {
        let Some(doc) = self.doc.as_ref() else { return };
        let rows = form::rows(doc);
        let schema = Which::of(doc).line();
        let text = qs(doc.text());
        let stamp = if doc.is_toml() { doc.stamp().map(|s| format!("{} {}", s.format, s.version)).unwrap_or_default() } else { String::new() };
        let (toml, modified, revision) = (doc.is_toml(), doc.modified(), i32::try_from(doc.revision()).unwrap_or(i32::MAX));
        // Announced as changed in place only while every row keeps its key: a key filled moves the
        // rows of its table (the filled one among the file's values, the rest after it), and a
        // field kept on a row that now holds another key would write what was typed for the first
        // into it (C-258).
        let same_keys = rows.len() == self.rows.len() && rows.iter().zip(&self.rows).all(|(a, b)| a.path == b.path);
        if !reset && same_keys {
            self.as_mut().rust_mut().rows = rows;
            if !self.rows.is_empty() {
                let last = i32::try_from(self.rows.len() - 1).unwrap_or(i32::MAX);
                let top = self.index(0, 0, &QModelIndex::default());
                let bottom = self.index(last, 0, &QModelIndex::default());
                self.as_mut().data_changed(&top, &bottom, &QList::default());
            }
        } else {
            // SAFETY: the rows change whole between the two calls.
            unsafe { self.as_mut().begin_reset_model() };
            self.as_mut().rust_mut().rows = rows;
            unsafe { self.as_mut().end_reset_model() };
        }
        self.as_mut().set_toml(toml);
        self.as_mut().set_stamp(qs(&stamp));
        self.as_mut().set_schema(qs(&schema));
        self.as_mut().set_text(text);
        self.as_mut().set_revision(revision);
        self.as_mut().set_modified(modified);
        // Where the text held fails to parse, if it does: the offset in UTF-16 units of the text
        // view's text, as the view counts it (a CR LF it reads as one line break counts one).
        let (stale, error, line, column, offset) = match self.doc.as_ref().and_then(|d| d.unparsed().map(|e| (d, e))) {
            Some((d, e)) => (true, qs(&e.to_string()), e.line, e.column, d.view_offset(e.offset)),
            None => (false, QString::default(), 0, 0, 0),
        };
        let int = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        self.as_mut().set_stale(stale);
        self.as_mut().set_error(error);
        self.as_mut().set_error_line(int(line));
        self.as_mut().set_error_column(int(column));
        self.as_mut().set_error_offset(int(offset));
    }

    fn open(mut self: Pin<&mut Self>, path: &QString) -> bool {
        let file = PathBuf::from(path.to_string());
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.as_mut().set_path(path.clone());
        self.as_mut().set_name(qs(&name));
        self.as_mut().rust_mut().file = file;
        self.reload()
    }

    fn reload(mut self: Pin<&mut Self>) -> bool {
        match Document::read(&self.file) {
            Ok(doc) => {
                self.as_mut().rust_mut().doc = Some(doc);
                self.as_mut().set_changed_on_disk(false);
                self.as_mut().show(true);
                true
            }
            Err(e) => self.fail(&e.to_string()),
        }
    }

    fn set_field(mut self: Pin<&mut Self>, row: i32, text: &QString) -> bool {
        let Some(r) = usize::try_from(row).ok().and_then(|i| self.rows.get(i)).cloned() else { return self.fail("no such field") };
        // A value the file holds keeps its kind; a key its table lacks takes the description's.
        let (kind, added) = match (&r.field, &r.fill) {
            (Some(f), _) => (f.value.kind(), None),
            (None, Some(Ok((table, kind)))) => (*kind, Some(table.clone())),
            (None, Some(Err(why))) => return self.fail(&format!("`{}`: {why}", r.path)),
            (None, None) => return self.fail("no such field"),
        };
        let value = match Scalar::parse(kind, &text.to_string()) {
            Ok(v) => v,
            Err(why) => return self.fail(&format!("`{}`: {why}", r.path)),
        };
        let key = match r.path.0.last() {
            Some(Segment::Key(k)) => k.clone(),
            _ => String::new(),
        };
        let set = match (self.as_mut().rust_mut().doc.as_mut(), added) {
            (Some(doc), None) => doc.set(&r.path, value),
            (Some(doc), Some(table)) => doc.insert(&table, &key, value),
            (None, _) => return self.fail("no file is open"),
        };
        match set {
            Ok(()) => {
                self.as_mut().show(false);
                true
            }
            Err(e) => self.fail(&e.to_string()),
        }
    }

    fn set_text_view(mut self: Pin<&mut Self>, text: &QString, edit: &QList<i32>, inserted: &QString) -> bool {
        let n: Vec<i32> = edit.iter().copied().collect();
        let [at, removed, added, kind, step] = [0, 1, 2, 3, 4].map(|i| n.get(i).copied().unwrap_or(-1));
        let step = match (kind, usize::try_from(step)) {
            (1, Ok(n)) => Step::New(n),
            (-1, Ok(n)) => Step::Undo(n),
            (2, Ok(n)) => Step::Redo(n),
            _ => Step::Same,
        };
        let edit = match (usize::try_from(at), usize::try_from(removed), usize::try_from(added)) {
            (Ok(at), Ok(removed), Ok(added)) => Some(ViewEdit { at, removed, added, step }),
            _ => None,
        };
        let set = match (self.as_mut().rust_mut().doc.as_mut(), edit) {
            (Some(doc), Some(edit)) => doc.set_view_text_held(&text.to_string(), edit, &inserted.to_string()),
            (Some(doc), None) => doc.set_view_text(&text.to_string(), None),
            (None, _) => return self.fail("no file is open"),
        };
        self.as_mut().show(false);
        set.is_ok()
    }

    fn write(mut self: Pin<&mut Self>, over: bool) -> bool {
        let file = self.file.clone();
        let written = match self.as_mut().rust_mut().doc.as_mut() {
            Some(doc) if over => doc.save_over(&file),
            Some(doc) => doc.save(&file),
            None => return self.fail("no file is open"),
        };
        match written {
            Ok(()) => {
                self.as_mut().set_changed_on_disk(false);
                self.as_mut().set_modified(false);
                self.as_mut().set_error(QString::default());
                true
            }
            Err(e) => {
                self.as_mut().set_changed_on_disk(e == SaveError::Changed);
                self.fail(&e.to_string())
            }
        }
    }

    /// # Safety
    /// `edit` is a live QObject, or null: QML passes the text view it names.
    unsafe fn watch(self: Pin<&mut Self>, edit: *mut qobject::QtObject) -> bool {
        // SAFETY: QML hands over the text view itself, alive for the call; the C++ side checks
        // null and that it holds a text document.
        unsafe { qobject::oficina_watch_edits(edit) }
    }

    /// # Safety
    /// `edit` is a live QObject, or null: QML passes the text view it names.
    unsafe fn forget_steps(mut self: Pin<&mut Self>, edit: *mut qobject::QtObject) -> bool {
        if let Some(doc) = self.as_mut().rust_mut().doc.as_mut() {
            doc.forget_steps();
        }
        // SAFETY: QML hands over the text view itself, alive for the call; the C++ side checks
        // null and that it holds a text document.
        unsafe { qobject::oficina_forget_steps(edit) }
    }

    /// # Safety
    /// `edit` is a live QObject, or null: QML passes the text view it names.
    unsafe fn compose(&self, edit: *mut qobject::QtObject, text: &QString) -> bool {
        // SAFETY: as for `watch`.
        unsafe { qobject::oficina_compose(edit, text) }
    }

    /// # Safety
    /// `edit` is a live QObject, or null: QML passes the text view it names.
    unsafe fn commit(&self, edit: *mut qobject::QtObject, text: &QString, start: i32, length: i32) -> bool {
        // SAFETY: as for `watch`.
        unsafe { qobject::oficina_commit(edit, text, start, length) }
    }

    fn save(self: Pin<&mut Self>) -> bool {
        self.write(false)
    }

    fn overwrite(self: Pin<&mut Self>) -> bool {
        self.write(true)
    }
}
