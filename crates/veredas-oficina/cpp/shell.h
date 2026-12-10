// Oficina's C++ side, inside the bridge seam: what Qt wants done in C++ before and around the QML
// engine (the docking library's front end, and in the tests' build the test server).
#pragma once

#include <cstdint>

#include "rust/cxx.h"

// Run the application until its window closes; `args` are the process's arguments.
::std::int32_t oficina_run(::rust::Vec<::rust::String> args);

class QObject;
class QString;

// Put `text` on the system's clipboard as it is (a hidden QML text edit's copy would rewrite a
// no-break space).
void oficina_set_clipboard(const QString &text);

// Have a QML text edit say where Qt makes each change of its text: its text document's
// `contentsChange`, narrowed to the characters it changed (Qt reports a layout's or an input
// method's change the same way), sets the `editAt`, `editRemoved` and `editAdded` properties the
// edit declares, before the edit's `textChanged`. A view's text alone cannot tell a no-break space
// typed over with a space from no change, nor which of two like line feeds went (C-253's second
// refute round). False if `edit` is null or holds no text document.
bool oficina_watch_edits(QObject *edit);

// Empty the undo stack of the QML text edit `edit` (and the watcher's count of it): the view's text
// is the document's anew, and no step from before is the view's to undo (C-253's seventh refute
// round: a text set equal to the view's leaves Qt's stack as it was). False if it holds no text
// document.
bool oficina_forget_steps(QObject *edit);

// What an input method does at the caret of the QML text edit `edit` as a person begins an
// accented letter: `text` shown as a composition, then dropped, nothing written. Qt reports it as a
// change of the caret's block (C-253's third refute round); a test sends it, so that the window's
// tests depend on no input method of the machine's.
bool oficina_compose(QObject *edit, const QString &text);

// What an input method does when a person's composition is done (a dead key's letter, a word of an
// engine's): `text` committed at the caret of the QML text edit `edit`, written as typed, over the
// `length` characters from `start` (from the caret, before it when negative). For a test.
bool oficina_commit(QObject *edit, const QString &text, int start, int length);

// Draw `document` (a JSON object: what `veredas_oficina::record::document` says a kept run's record
// holds) as a PDF/A-1b file at `path`, A4, written whole or not at all (C-259): its pages, or -1
// with why in `error`. On the window's thread, where Qt's fonts live.
::std::int32_t oficina_draw_pdf(const QString &document, const QString &path, QString &error);

// Qt Quick's own save dialog (where the system offers none: the offscreen platform, the tester
// machine's desktop as the release stages Qt) opens with its file name field empty though it has a
// file to offer, and keeps the name typed at its last opening: put `name` there, in the window of
// `item`, when that field shows. False where the dialog is the system's own (no such field).
bool oficina_offer_file_name(QObject *item, const QString &name);

// The folder the person's documents go to (Qt's standard location), or their home folder when it
// does not exist.
QString oficina_documents();
