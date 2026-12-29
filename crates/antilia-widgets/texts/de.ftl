### The texts of the widgets of Advanced Widgets in German, which an application adds to its own with
### `Texts::builder().widget_texts(&["de"])`. Each key starts with `antilia-` and the widget's name. They are worded
### as Advanced Widgets words them, and as Wicket does those Advanced Widgets takes from it.

## The copy button (#61).

# What screen readers read once the button copied its text.
antilia-clipboard-copied = Kopiert

## The data table (#62).

# The rows shown, among those the filter keeps: Wicket's NavigatorLabel.
antilia-table-rows = Zeige { $from } bis { $to } von { $of }
# Wicket's datatable.no-records-found.
antilia-table-no-rows = Kein Ergebnis
antilia-table-rows-error = Die Zeilen konnten nicht geladen werden.
# The buttons of the pages: Wicket's PagingNavigator.
antilia-table-first = Gehe zur ersten Seite
antilia-table-previous = Gehe zur vorherigen Seite
antilia-table-next = Gehe zur nächsten Seite
antilia-table-last = Gehe zur letzten Seite
antilia-table-confirm = Bestätigen
antilia-table-cancel = Abbrechen
antilia-table-select-row = Zeile auswählen
antilia-table-select-page = Alle Zeilen dieser Seite auswählen
antilia-table-more = Mehr anzeigen
antilia-table-page = Gehe zu Seite { $page }
antilia-table-rows-per-page = Zeilen pro Seite
antilia-table-selected-count = { $count } ausgewählt
antilia-table-clear-selection = Auswahl aufheben
antilia-table-page-selected = Alle { $count } Zeilen dieser Seite sind ausgewählt.
antilia-table-select-all = Alle { $total } Zeilen auswählen
antilia-table-all-selected = Alle { $total } Zeilen sind ausgewählt.
antilia-table-columns = Spalten
antilia-table-apply = Anwenden
antilia-table-export-csv = Als CSV exportieren
antilia-table-export-xlsx = Nach Excel exportieren
antilia-table-export-most = { $label } (nur die ersten { $count } Zeilen)
antilia-table-move-column = Spalte verschieben: ziehen oder mit den Pfeiltasten
antilia-table-resize-column = Spaltenbreite ändern

## The drop-down (#64).

antilia-dropdown-placeholder = Bitte wählen…
antilia-dropdown-filter = Filtern…
antilia-dropdown-no-match = Keine Treffer
antilia-dropdown-more = +{ $count } weitere
antilia-dropdown-remove = { $choice } entfernen


## The palette (#403).

antilia-palette-available-title = Verfügbar
antilia-palette-selected-title = Ausgewählt
antilia-palette-add = Hinzufügen
antilia-palette-add-all = Alle hinzufügen
antilia-palette-remove = Entfernen
antilia-palette-remove-all = Alle entfernen
antilia-palette-up = Nach oben
antilia-palette-down = Nach unten
antilia-palette-filter = Filtern…
antilia-palette-empty = Nichts hier

## The date picker (#64).

antilia-datepicker-symbols = TT MM JJJJ hh mm
antilia-datepicker-open = Datum wählen
antilia-datepicker-open-time = Datum und Uhrzeit wählen
antilia-datepicker-previous-month = Vorheriger Monat
antilia-datepicker-next-month = Nächster Monat
antilia-datepicker-previous-year = Vorheriges Jahr
antilia-datepicker-next-year = Nächstes Jahr
antilia-datepicker-previous-years = Vorherige Jahre
antilia-datepicker-next-years = Nächste Jahre
antilia-datepicker-choose-month = Monat wählen
antilia-datepicker-choose-year = Jahr wählen
antilia-datepicker-today = Heute
antilia-datepicker-now = Jetzt
antilia-datepicker-clear = Leeren
antilia-datepicker-close = Schließen
antilia-datepicker-hour = Stunde
antilia-datepicker-minute = Minute
antilia-datepicker-months = Januar, Februar, März, April, Mai, Juni, Juli, August, September, Oktober, November, Dezember
antilia-datepicker-months-short = Jan, Feb, Mär, Apr, Mai, Jun, Jul, Aug, Sep, Okt, Nov, Dez
antilia-datepicker-weekdays = Sonntag, Montag, Dienstag, Mittwoch, Donnerstag, Freitag, Samstag
antilia-datepicker-weekdays-short = So, Mo, Di, Mi, Do, Fr, Sa
antilia-datepicker-am = AM
antilia-datepicker-pm = PM
antilia-datepicker-pattern = dd.MM.yyyy
antilia-datepicker-pattern-time = dd.MM.yyyy, HH:mm
antilia-datepicker-pattern-time-12 = dd.MM.yyyy, hh:mm a
antilia-datepicker-day-label = { $weekday }, { $day }. { $month } { $year }
antilia-datepicker-month-title = { $month } { $year }
antilia-datepicker-years-title = { $first } – { $last }
antilia-datepicker-too-early = { $label } muss am { $min } oder später sein.
antilia-datepicker-too-late = { $label } muss am { $max } oder früher sein.
antilia-timefield-too-early = { $label } muss { $min } oder später sein.
antilia-timefield-too-late = { $label } muss { $max } oder früher sein.
antilia-datepicker-twice = { $label }: { $time } kommt in der Zeitzone { $zone } wegen der Zeitumstellung zweimal vor; wähle eine der beiden oder eine andere Zeit.
antilia-datepicker-never = { $label }: { $time } gibt es in der Zeitzone { $zone } wegen der Zeitumstellung nicht; wähle eine andere Zeit.

## The auto-complete and the chips (#64).

antilia-autocomplete-placeholder = Tippen zum Suchen…
antilia-autocomplete-no-match = Keine Treffer
antilia-autocomplete-searching = Suche…
antilia-autocomplete-remove = { $choice } entfernen
antilia-autocomplete-too-many = Höchstens { $max } Werte.

## The dialog (#63).

# The title of the button closing a dialog, unless its template gives one: Advanced Widgets' Modal.close.
antilia-dialog-close = Schließen
antilia-dialog-discard-title = Änderungen verwerfen?
antilia-dialog-discard-message = Die Änderungen sind nicht gespeichert.
antilia-dialog-keep = Weiter bearbeiten
antilia-dialog-discard = Verwerfen
antilia-floating-panel-close = Schließen
antilia-popover-close = Schließen

## The notifications (#63), Advanced Widgets' Notifications.*.

# The title of the button closing a notification.
antilia-notifications-close = Schließen
# The name of the stacks, for screen readers.
antilia-notifications-label = Mitteilungen
# The titles of the levels, for the notifications without one of their own, such as the page's feedback messages.
antilia-notifications-success = Erfolg
antilia-notifications-error = Fehler
antilia-notifications-warning = Warnung
antilia-notifications-info = Information

## The uploader (#66).

antilia-uploader-list = Uploads
antilia-uploader-queued = Wartet, bis sie an der Reihe ist
antilia-uploader-ready = Bereit zum Senden
antilia-uploader-starting = Startet…
antilia-uploader-sent = { $sent } von { $size }
antilia-uploader-rate = { $rate }/s
antilia-uploader-remaining = noch { $time }
antilia-uploader-paused = Angehalten bei { $sent } von { $size }
antilia-uploader-retrying = Die Verbindung ist abgebrochen, neuer Versuch in { $time }
antilia-uploader-offline = Offline: geht weiter, sobald das Netz zurück ist
antilia-uploader-interrupted = Angehalten bei { $sent } von { $size }: wählen Sie die Datei erneut, um fortzufahren
antilia-uploader-disconnected = Verbindung verloren bei { $sent } von { $size }: wartet auf sie
antilia-uploader-done = { $size } hochgeladen
antilia-uploader-failed = Der Upload ist fehlgeschlagen
antilia-uploader-lost = Die Verbindung zum Server ist abgebrochen
antilia-uploader-server-error = Der Server hat den Upload abgelehnt ({ $status })
antilia-uploader-processing = { $size } gesendet, der Server nimmt die Dateien an…
antilia-uploader-blocked = Warten Sie, bis der Upload endet: die Anfrage wurde angehalten
antilia-uploader-canceled = Abgebrochen
antilia-uploader-too-large = Größer als { $size }, das Maximum für eine Datei
antilia-uploader-pause = { $file } anhalten
antilia-uploader-resume = { $file } fortsetzen
antilia-uploader-start = { $file } starten
antilia-uploader-cancel = { $file } abbrechen
antilia-uploader-remove = { $file } aus der Liste entfernen
antilia-uploader-pause-all = Alle anhalten
antilia-uploader-resume-all = Alle fortsetzen
antilia-uploader-clear-finished = Beendete entfernen
antilia-uploader-reconnected = Die Verbindung ist wieder da. Die Uploads fortsetzen?
antilia-uploader-recalled = Früher begonnene Uploads sind nicht fertig geworden. Fortsetzen? Wählen Sie ihre Dateien erneut.
antilia-uploader-resume-uploads = Fortsetzen
antilia-uploader-cancel-uploads = Abbrechen
antilia-uploader-continue-uploads = Weiter
antilia-uploader-discard-uploads = Verwerfen
antilia-uploader-continue-file = { $file } fortsetzen: erneut wählen
antilia-picker-choose = Datei auswählen…
antilia-picker-choose-many = Dateien auswählen…
antilia-picker-drop = Datei hierher ziehen oder
antilia-picker-drop-many = Dateien hierher ziehen oder
antilia-picker-browse = durchsuchen
antilia-picker-none = Keine Datei ausgewählt
antilia-picker-clear = Auswahl aufheben
antilia-picker-rejected = Nicht angenommen: { $file }
antilia-picker-chosen = { $count } Dateien, { $size }
antilia-picker-too-large = { $file }: größer als { $size }, das Höchste für eine Datei
antilia-picker-too-many = { $count } Dateien, mehr als die { $most }, die auf einmal gehen
antilia-picker-too-much = { $size } zusammen, mehr als die { $most }, die auf einmal gehen
antilia-picker-remove = { $file } entfernen
antilia-upload-too-large = Größer als { $size }, das Maximum für eine Datei.
antilia-upload-too-many =
    { $count ->
        [one] Höchstens eine Datei: entfernen Sie sie zuerst.
       *[other] Höchstens { $count } Dateien: entfernen Sie zuerst eine.
    }
antilia-upload-too-many-at-once = Höchstens { $count } Uploads zugleich: beenden oder brechen Sie zuerst einen ab.
antilia-upload-wrong-type = Die Datei ist von keiner Art, die dieses Feld annimmt.
antilia-upload-none = Keine Datei gewählt.
antilia-upload-too-much = Die Dateien wiegen zusammen mehr als { $total }, das Höchste auf einmal.
antilia-upload-grant = Diese Seite ist zu alt, um den Upload fortzusetzen: laden Sie sie neu.
antilia-upload-no-room = Der Server hat gerade keinen Platz für die Datei: versuchen Sie es später erneut.
antilia-upload-lost = Der Server hat den Upload nicht mehr: wählen Sie die Datei erneut.
antilia-upload-missing = Ein Upload ist nicht fertig oder nicht mehr da: wählen Sie seine Datei erneut.

## The tabs (#65).

# The button that opens the menu of all tabs, when they do not fit: TabsOverflowMenuBehavior.
antilia-tabs-all = Alle Tabs
antilia-tabs-close = Schließen
antilia-tabs-close-tab = { $tab } schließen
antilia-tabs-modified = Nicht gespeicherte Änderungen
antilia-tabs-close-modified-title = { $tab } schließen?
antilia-tabs-close-modified = Die Änderungen in { $tab } sind nicht gespeichert. Den Tab schließen und sie verlieren?
antilia-tabs-discard = Schließen und verlieren
antilia-tabs-keep = Geöffnet lassen

antilia-tree-expand = Aufklappen
antilia-tree-collapse = Zuklappen
antilia-tree-empty = Nichts anzuzeigen
antilia-tree-loading = Wird geladen…

antilia-infinite-list-loading = Wird geladen…
antilia-infinite-list-end = Alle { $count } werden angezeigt
antilia-infinite-list-most = Die ersten { $shown } von { $count } werden angezeigt
antilia-infinite-list-empty = Nichts anzuzeigen
antilia-infinite-list-more = Mehr anzeigen
antilia-infinite-list-earlier = Frühere anzeigen

## The breadcrumb (#117): its name, and the button showing the crumbs hidden.

antilia-breadcrumb-label = Brotkrümelnavigation
antilia-breadcrumb-more = Den ganzen Pfad zeigen ({ $count } weitere)
## The split panel (#115): its divider and the buttons on it.

antilia-split-divider = Ziehen oder die Pfeiltasten benutzen, um die Bereiche anzupassen
antilia-split-collapse-left = Linken Bereich ausblenden
antilia-split-collapse-right = Rechten Bereich ausblenden
antilia-split-collapse-top = Oberen Bereich ausblenden
antilia-split-collapse-bottom = Unteren Bereich ausblenden
antilia-split-restore = Beide Bereiche zeigen

## The resizable elements (#417): the handle.

antilia-resizable-handle = Ziehen oder die Pfeiltasten benutzen, um die Größe anzupassen

## The throttle (#419): a session's slowdown, and the button that opens it.

antilia-throttle-delay = Ajax-Verzögerung
antilia-throttle-upload = Upload-Geschwindigkeit
antilia-throttle-hint = Nur für diese Sitzung wartet der Server vor jeder Ajax-Anfrage und liest gesendete Dateien mit der gewählten Geschwindigkeit: die Seite wie in einem langsamen Netz.
antilia-throttle-timerless = Der Server hat keinen Zeitgeber: nichts wird langsamer.
antilia-throttle-delay-none = Keine
antilia-throttle-delay-half-second = 0,5 s
antilia-throttle-delay-second = 1 s
antilia-throttle-delay-two-seconds = 2 s
antilia-throttle-delay-five-seconds = 5 s
antilia-throttle-upload-full = Volle Geschwindigkeit
antilia-throttle-upload-megabyte = 1 MB/s
antilia-throttle-upload-quarter-megabyte = 256 kB/s
antilia-throttle-upload-slow = 64 kB/s
antilia-throttle-button = Ajax und Uploads verlangsamen
antilia-throttle-title = Verlangsamen
antilia-throttle-state-delay = Ajax +{ $delay }
antilia-throttle-state-upload = Uploads { $speed }

## The menu (#113).

# The accessible name of the menu bar, which a page names its own way for one menu.
antilia-menu-label = Menü

## The wizard (#65).

# Its buttons: the step before, the step after, and the end, on the last step.
antilia-wizard-previous = Zurück
antilia-wizard-next = Weiter
antilia-wizard-finish = Fertigstellen
antilia-wizard-cancel = Abbrechen
antilia-wizard-first = Zum Anfang
antilia-wizard-last = Zum Ende
antilia-wizard-steps = Schritte

## The CRUD panel (#155).

# The search of the toolbar, its field's label for screen readers and its button, and the button of a new record.
antilia-crud-search-label = Suchen
antilia-crud-search = Suchen
antilia-crud-filters = { $count ->
    [0] Filter
   *[other] Filter ({ $count })
}
antilia-crud-filter = Filtern
antilia-crud-filter-clear = Zurücksetzen
antilia-crud-filter-from = Von
antilia-crud-filter-to = Bis
antilia-crud-filter-any = Beliebig
antilia-crud-filter-yes = Ja
antilia-crud-filter-no = Nein
antilia-crud-saved-view-name = Name der Ansicht
antilia-crud-saved-view-shared = Mit anderen teilen
antilia-crud-saved-view-save = Ansicht speichern
antilia-crud-saved-view-saved = Die Ansicht „{ $view }“ wurde gespeichert.
antilia-crud-saved-view-not-saved = Die Ansicht wurde nicht gespeichert: Melden Sie sich an, geben Sie ihr einen Namen oder löschen Sie zuerst eine Ihrer Ansichten.
antilia-crud-saved-view-deleted = Die Ansicht „{ $view }“ wurde gelöscht.
antilia-crud-saved-view-gone = Diese Ansicht gibt es nicht mehr.
antilia-crud-saved-view-shared-mark = geteilt
antilia-crud-saved-view-delete = Löschen
antilia-crud-facets = Eingrenzen
antilia-crud-facets-apply = Anwenden
antilia-crud-facets-more = Mehr
antilia-crud-facets-less = Weniger
antilia-crud-facets-clear = Alle entfernen
antilia-crud-facets-remove = Entfernen
antilia-crud-facets-search = Werte durchsuchen
antilia-crud-facets-pick = Auswählen…
antilia-crud-pick-confirm = Auswählen
antilia-crud-new = Neu
# The column of the rows' actions, and the actions.
antilia-crud-actions = Aktionen
antilia-crud-edit = Bearbeiten
antilia-crud-delete = Löschen
# The dialog that creates or edits a record, and its buttons.
antilia-crud-new-title = Neuer Datensatz
antilia-crud-edit-title = Datensatz bearbeiten
antilia-crud-edit-title-record = { $record } bearbeiten
antilia-crud-save = Speichern
antilia-crud-cancel = Abbrechen
# The dialog that asks before deleting a record; `-record` when the application names it.
antilia-crud-delete-title = Datensatz löschen
antilia-crud-delete-question = Diesen Datensatz löschen? Das lässt sich nicht rückgängig machen.
antilia-crud-delete-question-record = „{ $record }“ löschen? Das lässt sich nicht rückgängig machen.
# What the panel did.
antilia-crud-added = Der Datensatz wurde hinzugefügt.
antilia-crud-added-record = „{ $record }“ wurde hinzugefügt.
antilia-crud-saved = Der Datensatz wurde gespeichert.
antilia-crud-saved-record = „{ $record }“ wurde gespeichert.
antilia-crud-deleted = Der Datensatz wurde gelöscht.
antilia-crud-deleted-record = „{ $record }“ wurde gelöscht.
# A record changed by someone else since it was read is neither saved nor deleted.
antilia-crud-changed = Jemand anderes hat diesen Datensatz geändert, seit Sie ihn geöffnet haben; er wurde nicht gespeichert. Schließen Sie ihn und öffnen Sie ihn erneut, um die Änderungen zu sehen.
antilia-crud-delete-changed = Jemand anderes hat diesen Datensatz geändert, seit Sie ihn löschen wollten; er wurde nicht gelöscht.
antilia-crud-taken = Ein anderer Datensatz hat diesen Schlüssel bereits; er wurde nicht hinzugefügt.
antilia-crud-refused = Die Datenbank hat diesen Datensatz abgelehnt; er wurde nicht gespeichert. Prüfen Sie seine Werte und versuchen Sie es erneut.
# What the database refused, by the kind of constraint: at the fields it is about, or above the form.
antilia-crud-refused-unique = Ein anderer Datensatz hat bereits einen Wert, der eindeutig sein muss; dieser Datensatz wurde nicht gespeichert.
antilia-crud-refused-reference = Der Datensatz, auf den dieser verweist, ist nicht vorhanden; er wurde nicht gespeichert. Wählen Sie einen anderen.
antilia-crud-refused-check = Die Datenbank nimmt diesen Wert nicht an; der Datensatz wurde nicht gespeichert. Prüfen Sie ihn und versuchen Sie es erneut.
antilia-crud-refused-required = Ein Wert, den die Datenbank braucht, fehlt; der Datensatz wurde nicht gespeichert.
antilia-crud-delete-refused = Die Datenbank hat das Löschen dieses Datensatzes abgelehnt; er wurde nicht gelöscht. Möglicherweise verweisen noch andere Datensätze auf ihn.
# A row that is no longer in the list: deleted since, or a key the list did not show.
antilia-crud-gone = Dieser Datensatz ist nicht mehr in der Liste. Die Liste wurde neu geladen.

## The themes (#223), Advanced Widgets' ThemeChoice.

# The label of the choice, and the label of each theme: the browser's light or dark one, then Advanced Widgets'.
antilia-theme-choice = Design
antilia-theme-browser = Automatisch (hell oder dunkel)
antilia-theme-default = Standard (orange)
antilia-theme-blue = Blau
antilia-theme-red = Rot
antilia-theme-grey = Grau
antilia-theme-green = Grün
antilia-theme-navy = Marineblau
antilia-theme-light-blue = Hellblau
antilia-theme-magenta = Magenta
antilia-theme-rose = Rosé
antilia-theme-dark = Dunkel
antilia-theme-bootstrap = Bootstrap
antilia-theme-bootstrap-dark = Bootstrap (dunkel)

## The looks (#223), Advanced Widgets' LookChoice.

# The label of the choice, and the label of each look: the widgets' own, then those of a framework of CSS.
antilia-look-choice = Darstellung
antilia-look-antilia = Antilia
antilia-look-bootstrap = Bootstrap
antilia-look-daisyui = daisyUI

## The theme editor (#231), Advanced Widgets' ThemeEditorPanel.

antilia-theme-editor-start = Ausgehend von
antilia-theme-editor-again = Neu beginnen
antilia-theme-editor-scheme = Farben
antilia-theme-editor-light = Hell
antilia-theme-editor-dark = Dunkel
antilia-theme-editor-name = Name
antilia-theme-editor-class = Klassenname
antilia-theme-editor-apply = Anwenden
antilia-theme-editor-pick = Farbe von { $property } wählen
antilia-theme-editor-css = Das Stylesheet Ihres Farbschemas
antilia-theme-editor-rust = Ihr Farbschema in Rust
antilia-theme-editor-download-css = CSS herunterladen
antilia-theme-editor-download-rust = Rust herunterladen
antilia-theme-editor-copy-css = CSS kopieren
antilia-theme-editor-copy-rust = Rust kopieren
antilia-theme-editor-yours = Ihr Farbschema:
antilia-theme-editor-copy = In die Zwischenablage kopieren
antilia-theme-editor-contrast = { $foreground } auf { $background } hat einen Kontrast von { $ratio }:1, weniger als die { $needed }:1, die WCAG verlangt.
antilia-theme-editor-contrast-fine = Jeder Text hat den Kontrast, den WCAG verlangt.
antilia-theme-editor-empty = Geben Sie einen Wert ein.
antilia-theme-editor-too-long = Der Wert ist zu lang.
antilia-theme-editor-not-a-color = Das ist keine Farbe: Schreiben Sie #rrggbb, rgb(…), hsl(…) oder transparent.
antilia-theme-editor-out-of-range = Eine Zahl liegt außerhalb ihres Bereichs.
antilia-theme-editor-not-a-shadow = Das ist kein Schatten: Schreiben Sie Längen und eine Farbe, etwa 0 1px 3px rgba(0, 0, 0, 0.2), oder none.
antilia-theme-editor-refused = Verwenden Sie nur Kleinbuchstaben, Ziffern und Bindestriche.
antilia-theme-editor-taken = Ein Farbschema von Advanced Widgets hat das bereits.
antilia-theme-editor-property-primary = Überschriften, der Balken eines Fortschrittsbalkens
antilia-theme-editor-property-primary-dark = Rahmen und Verläufe neben der Hauptfarbe
antilia-theme-editor-property-on-primary = Text auf der Hauptfarbe
antilia-theme-editor-property-accent = Links, Fokus und Ziehmarkierungen
antilia-theme-editor-property-text = Text
antilia-theme-editor-property-surface = Hintergrund von Inhalten, etwa Zeilen
antilia-theme-editor-property-surface-alt = abwechselnder Hintergrund, etwa jede zweite Zeile
antilia-theme-editor-property-hover = Hintergrund des Inhalts unter dem Zeiger
antilia-theme-editor-property-selected = Hintergrund ausgewählter Inhalte
antilia-theme-editor-property-highlight = Hintergrund von Hinweisen
antilia-theme-editor-property-toolbar = Hintergrund von Werkzeugleisten
antilia-theme-editor-property-border = Rahmen
antilia-theme-editor-property-progress = der gefüllte Teil eines Fortschrittsbalkens
antilia-theme-editor-property-progress-dark = das Verlaufsende des gefüllten Teils
antilia-theme-editor-property-track = der leere Teil eines Fortschrittsbalkens
antilia-theme-editor-property-veil = die Abdunkelung über Inhalten, die ein Schleier oder ein Dialog sperrt
antilia-theme-editor-property-color-scheme = das Farbschema der Formularelemente
antilia-theme-editor-property-success = die Farbe von Gelungenem, etwa einer Erfolgsmitteilung
antilia-theme-editor-property-error = die Farbe von Fehlgeschlagenem, etwa einer Fehlermitteilung
antilia-theme-editor-property-warning = die Farbe von dem, was Aufmerksamkeit verlangt, etwa einer Warnung
antilia-theme-editor-property-info = die Farbe von Informationen, etwa einer Informationsmitteilung
antilia-theme-editor-property-page = der Hintergrund der Seite, um den Inhalt
antilia-theme-editor-property-nav = der Hintergrund der Navigation, etwa einer Seitenleiste
antilia-theme-editor-property-primary-soft = ein sanfter Ton der Primärfarbe, hinter dem aktuellen Eintrag eines Menüs
antilia-theme-editor-property-primary-text = die Primärfarbe als Text, etwa für den aktuellen Eintrag eines Menüs oder den Text eines Chips
antilia-theme-editor-property-muted = sekundärer Text, etwa Hinweise und Beschriftungen
antilia-theme-editor-property-accent-hover = Links unter dem Zeiger
antilia-theme-editor-property-shadow = der Schatten erhöhter Inhalte, etwa von Karten
antilia-theme-editor-property-focus = der Ring um ein fokussiertes Element

## The desktop (#418): its taskbar, its windows' buttons, its menus and its dialogs.

antilia-desktop-taskbar = Fenster
antilia-desktop-move = Taskleiste verschieben: ziehen oder eine Pfeiltaste drücken
antilia-desktop-menu = Alle Fenster
antilia-desktop-new-window = Ein Fenster öffnen
antilia-desktop-panes = Arbeitsflächen
antilia-desktop-default-pane = Haupt
antilia-desktop-new-pane = Neue Arbeitsfläche
antilia-desktop-new-pane-name = Arbeitsfläche { $number }
antilia-desktop-rename-pane = Arbeitsfläche umbenennen
antilia-desktop-rename-pane-title = { $pane } umbenennen
antilia-desktop-remove-pane = Arbeitsfläche entfernen
antilia-desktop-pane-name = Name
antilia-desktop-move-to-pane = Auf eine andere Arbeitsfläche verschieben
antilia-desktop-move-to-new-pane = Neue Arbeitsfläche…
antilia-desktop-minimize = Minimieren
antilia-desktop-maximize = Maximieren
antilia-desktop-restore = Wiederherstellen
antilia-desktop-close = Schließen
antilia-desktop-grid = Fenster kacheln
antilia-desktop-columns = Fenster nebeneinander
antilia-desktop-rows = Fenster untereinander
antilia-desktop-cascade = Fenster überlappend anordnen
antilia-desktop-expand = Seite füllen
antilia-desktop-collapse = Zurück in die Seite
antilia-desktop-open-windows = Geöffnet
antilia-desktop-closed-windows = Geschlossen
antilia-desktop-close-modified-title = { $window } schließen?
antilia-desktop-close-modified = Die Änderungen in { $window } sind nicht gespeichert. Das Fenster schließen und sie verlieren?
antilia-desktop-discard = Schließen und verlieren
antilia-desktop-keep = Geöffnet lassen
antilia-desktop-ok = OK
antilia-desktop-cancel = Abbrechen

## The code editor (#421): its handle, and CodeMirror's phrases.

antilia-code-editor-resize = Ziehen oder die Pfeiltasten nutzen, um die Größe des Editors zu ändern
antilia-code-editor-find = Suchen
antilia-code-editor-replace = Ersetzen
antilia-code-editor-next = weiter
antilia-code-editor-previous = zurück
antilia-code-editor-all = alle
antilia-code-editor-match-case = Groß-/Kleinschreibung
antilia-code-editor-regexp = regulärer Ausdruck
antilia-code-editor-by-word = ganzes Wort
antilia-code-editor-replace-one = ersetzen
antilia-code-editor-replace-all = alle ersetzen
antilia-code-editor-close = schließen
antilia-code-editor-current-match = aktueller Treffer
antilia-code-editor-on-line = in Zeile
antilia-code-editor-replaced-matches = $ Treffer ersetzt
antilia-code-editor-replaced-match = Treffer in Zeile $ ersetzt
antilia-code-editor-go-to-line = Gehe zu Zeile
antilia-code-editor-go = los
antilia-code-editor-control-character = Steuerzeichen
antilia-code-editor-selection-deleted = Auswahl gelöscht
antilia-code-editor-folded-code = eingeklappter Code
antilia-code-editor-unfold = ausklappen
antilia-code-editor-fold-line = Zeile einklappen
antilia-code-editor-unfold-line = Zeile ausklappen
antilia-code-editor-folded-lines = Zeilen eingeklappt
antilia-code-editor-unfolded-lines = Zeilen ausgeklappt
antilia-code-editor-to = bis
antilia-code-editor-diagnostics = Diagnosen
antilia-code-editor-no-diagnostics = Keine Diagnosen
antilia-code-editor-errors = Fehler im Text
antilia-json-end = Zeile { $line }, Spalte { $column }: das JSON endet zu früh.
antilia-json-value = Zeile { $line }, Spalte { $column }: ein Wert wurde erwartet, nicht { $found }.
antilia-json-name = Zeile { $line }, Spalte { $column }: ein Name in doppelten Anführungszeichen wurde erwartet, nicht { $found }.
antilia-json-colon = Zeile { $line }, Spalte { $column }: ':' wurde erwartet, nicht { $found }.
antilia-json-object-next = Zeile { $line }, Spalte { $column }: ',' oder '{"}"}' wurde erwartet, nicht { $found }.
antilia-json-array-next = Zeile { $line }, Spalte { $column }: ',' oder ']' wurde erwartet, nicht { $found }.
antilia-json-trailing = Zeile { $line }, Spalte { $column }: nach dem Wert sollte nichts folgen, es folgt aber { $found }.
antilia-json-string = Zeile { $line }, Spalte { $column }: { $found } ist hier in einer Zeichenkette nicht erlaubt.
antilia-json-number = Zeile { $line }, Spalte { $column }: die Zahl ist bei { $found } ungültig.
antilia-markdown-preview-label = Vorschau
antilia-markdown-preview-placeholder = Nichts zur Vorschau

## The rich text editor (#422): its toolbars, their menus and forms, its count and its errors.

antilia-rich-text-editor-tool-heading = Textformat
antilia-rich-text-editor-tool-bold = Fett
antilia-rich-text-editor-tool-italic = Kursiv
antilia-rich-text-editor-tool-underline = Unterstrichen
antilia-rich-text-editor-tool-strike = Durchgestrichen
antilia-rich-text-editor-tool-code = Code
antilia-rich-text-editor-tool-superscript = Hochgestellt
antilia-rich-text-editor-tool-subscript = Tiefgestellt
antilia-rich-text-editor-tool-text-color = Textfarbe
antilia-rich-text-editor-tool-text-background = Hintergrundfarbe
antilia-rich-text-editor-tool-link = Link
antilia-rich-text-editor-tool-bullet-list = Aufzählung
antilia-rich-text-editor-tool-ordered-list = Nummerierte Liste
antilia-rich-text-editor-tool-task-list = Aufgabenliste
antilia-rich-text-editor-tool-blockquote = Zitat
antilia-rich-text-editor-tool-code-block = Codeblock
antilia-rich-text-editor-tool-horizontal-rule = Horizontale Linie
antilia-rich-text-editor-tool-table = Tabelle
antilia-rich-text-editor-tool-image = Bild
antilia-rich-text-editor-tool-align-left = Linksbündig
antilia-rich-text-editor-tool-align-center = Zentriert
antilia-rich-text-editor-tool-align-right = Rechtsbündig
antilia-rich-text-editor-tool-align-justify = Blocksatz
antilia-rich-text-editor-tool-clear-formatting = Formatierung entfernen
antilia-rich-text-editor-tool-undo = Rückgängig
antilia-rich-text-editor-tool-redo = Wiederholen
antilia-rich-text-editor-paragraph = Absatz
antilia-rich-text-editor-plain-code = Klartext
antilia-rich-text-editor-heading = Überschrift { $level }
antilia-rich-text-editor-default-color = Standard
antilia-rich-text-editor-no-background = Keine
antilia-rich-text-editor-recent-colors = Zuletzt verwendet
antilia-rich-text-editor-color-gray = Grau
antilia-rich-text-editor-color-brown = Braun
antilia-rich-text-editor-color-red = Rot
antilia-rich-text-editor-color-orange = Orange
antilia-rich-text-editor-color-yellow = Gelb
antilia-rich-text-editor-color-lime = Limette
antilia-rich-text-editor-color-green = Grün
antilia-rich-text-editor-color-teal = Blaugrün
antilia-rich-text-editor-color-cyan = Cyan
antilia-rich-text-editor-color-blue = Blau
antilia-rich-text-editor-color-indigo = Indigo
antilia-rich-text-editor-color-purple = Lila
antilia-rich-text-editor-color-pink = Rosa
antilia-rich-text-editor-table-insert = Tabelle einfügen
antilia-rich-text-editor-table-row-before = Zeile oberhalb einfügen
antilia-rich-text-editor-table-row-after = Zeile unterhalb einfügen
antilia-rich-text-editor-table-row-delete = Zeile löschen
antilia-rich-text-editor-table-column-before = Spalte davor einfügen
antilia-rich-text-editor-table-column-after = Spalte danach einfügen
antilia-rich-text-editor-table-column-delete = Spalte löschen
antilia-rich-text-editor-table-header-row = Kopfzeile
antilia-rich-text-editor-table-delete = Tabelle löschen
antilia-rich-text-editor-link-address = Adresse
antilia-rich-text-editor-link-new-tab = In neuem Tab öffnen
antilia-rich-text-editor-link-invalid = Links führen nur zu Web- oder E-Mail-Adressen.
antilia-rich-text-editor-link-remove = Link entfernen
antilia-rich-text-editor-image-address = Bildadresse
antilia-rich-text-editor-image-text = Text für Screenreader
antilia-rich-text-editor-image-invalid = Diese Bildadresse ist nicht erlaubt.
antilia-rich-text-editor-image-remove = Bild entfernen
antilia-rich-text-editor-apply = Übernehmen
antilia-rich-text-editor-cancel = Abbrechen
antilia-rich-text-editor-toolbar = Formatierung
antilia-rich-text-editor-bubble = Formatierung der Auswahl
antilia-rich-text-editor-characters = { $count } Zeichen
antilia-rich-text-editor-character = { $count } Zeichen
antilia-rich-text-editor-characters-of-limit = { $count } von { $limit } Zeichen
antilia-rich-text-editor-words = { $count } Wörter
antilia-rich-text-editor-word = { $count } Wort
antilia-rich-text-editor-task = Aufgabe: { $task }
antilia-rich-text-editor-paste-lost = Ein Teil des Eingefügten wurde weggelassen: { $lost }.
antilia-rich-text-editor-paste-scripts = Skripte
antilia-rich-text-editor-paste-embedded = eingebettete Inhalte
antilia-rich-text-editor-paste-forms = Formularfelder
antilia-rich-text-editor-paste-images = Bilder
antilia-rich-text-editor-paste-tables = Tabellen
antilia-rich-text-editor-paste-links = Links
antilia-rich-text-editor-paste-formatting = Formatierungen
antilia-rich-text-editor-resize = Ziehen oder die Pfeiltasten nutzen, um die Größe des Editors zu ändern
antilia-rich-text-editor-rejected = Der Text enthält, was der Editor nicht annimmt: { $names }

# The uploads of the rich text editor (#422).
antilia-rich-text-editor-tool-images = Bilder im Text
antilia-rich-text-editor-tool-stored-image = Bild aus dem Speicher einfügen
antilia-rich-text-editor-tool-attachment = Datei anhängen
antilia-rich-text-editor-tool-attachments = Dateien des Textes
antilia-rich-text-editor-upload-images = Bilder hochladen…
antilia-rich-text-editor-upload-images-title = Bilder hochladen
antilia-rich-text-editor-drop-images = Bilder hier ablegen
antilia-rich-text-editor-choose-images = Bilder auswählen…
antilia-rich-text-editor-attach-files = Dateien anhängen…
antilia-rich-text-editor-attach-files-title = Dateien anhängen
antilia-rich-text-editor-drop-files = Dateien hier ablegen
antilia-rich-text-editor-choose-files = Dateien auswählen…
antilia-rich-text-editor-insert = Einfügen
antilia-rich-text-editor-close = Schließen
antilia-rich-text-editor-upload = Hochladen
antilia-rich-text-editor-scale-title = Zu große Bilder
antilia-rich-text-editor-scale-text = Diese Bilder sind größer als { $most } Pixel. Wählen Sie die zu verkleinernden aus; die anderen werden weggelassen.
antilia-rich-text-editor-find-images = Name des Bildes
antilia-rich-text-editor-uploading = { $name } wird hochgeladen…
antilia-rich-text-editor-attaching = { $name } wird angehängt…
antilia-rich-text-editor-cancel-upload = Hochladen von { $name } abbrechen
antilia-rich-text-editor-upload-done = Hochgeladen
antilia-rich-text-editor-upload-failed = { $name } konnte nicht hochgeladen werden.
antilia-rich-text-editor-upload-too-large = { $name } ist größer als { $size }.
antilia-rich-text-editor-upload-type = { $name } ist kein Bild eines Typs, den der Editor annimmt: { $types }.
antilia-rich-text-editor-upload-unscanned = { $name } konnte nicht geprüft werden, daher nimmt der Editor sie nicht an.
antilia-rich-text-editor-upload-too-many = Höchstens { $count } Bilder auf einmal: { $left } weggelassen.
antilia-rich-text-editor-upload-too-big = { $name } hat { $size } Pixel, mehr als { $most }.
antilia-rich-text-editor-attachment-type = { $name } ist keine Datei eines Typs, den der Editor annimmt: { $types }.
antilia-rich-text-editor-attach-too-many = Höchstens { $count } Dateien auf einmal: { $left } weggelassen.
antilia-rich-text-editor-remove-file = { $name } entfernen
antilia-rich-text-editor-delete-file = { $name } löschen
antilia-rich-text-editor-no-images = Der Text hat keine Bilder.
antilia-rich-text-editor-no-attachments = Der Text hat keine Dateien.
antilia-rich-text-editor-the-image = Das Bild
antilia-rich-text-editor-the-file = Die Datei
antilia-rich-text-editor-finding-images = Suche…
antilia-rich-text-editor-no-stored-images = Keine gespeicherten Bilder gefunden.
antilia-rich-text-editor-scale-down = { $name } auf { $size } verkleinern
antilia-rich-text-editor-store-permanently = Dauerhaft speichern
antilia-rich-text-editor-issue-spelling = Rechtschreibung
antilia-rich-text-editor-issue-grammar = Grammatik
antilia-rich-text-editor-issue-style = Stil
antilia-rich-text-editor-issue-replacements = Ersetzungen
antilia-rich-text-editor-issue-replace = Durch { $text } ersetzen
antilia-rich-text-editor-issue-delete = Löschen
antilia-rich-text-editor-issue-none = Kein Vorschlag
antilia-rich-text-editor-issue-ignore = Ignorieren
antilia-rich-text-editor-issue-close = Schließen
antilia-rich-text-editor-suggestions = Vorschläge
antilia-rich-text-editor-suggestions-none = Nichts gefunden
antilia-rich-text-editor-suggestions-finding = Suche…
antilia-rich-text-editor-proofread-failed = Der Text konnte nicht geprüft werden.
antilia-rich-text-editor-suggest-failed = Es konnte nichts gefunden werden.
antilia-rich-text-editor-permanent-failed = { $name } konnte nicht dauerhaft gespeichert werden.
antilia-chart-empty = Keine Datensätze zum Zeichnen.
antilia-chart-others = Andere
antilia-qr-code = QR-Code
antilia-event-calendar-previous = Zurück
antilia-event-calendar-next = Weiter
antilia-event-calendar-today = Heute
antilia-event-calendar-month = Monat
antilia-event-calendar-week = Woche
antilia-event-calendar-day = Tag
antilia-event-calendar-all-day = Ganztägig
antilia-event-calendar-more = { $count } weitere
antilia-crud-view-table = Tabelle
antilia-crud-view-chart = Diagramm
antilia-crud-chart-by = Gruppieren nach
antilia-crud-chart-by-month = { $column } nach Monat
antilia-crud-chart-by-year = { $column } nach Jahr
antilia-crud-chart-measure = Anzeigen
antilia-crud-chart-count = Anzahl
antilia-crud-chart-sum = Summe von { $column }
antilia-crud-chart-average = Durchschnitt von { $column }
antilia-crud-chart-show = Zeichnen
antilia-crud-chart-more = Die { $groups } größten Gruppen; die übrigen sind ausgelassen.
antilia-crud-view-groups = Gruppen
antilia-crud-groups-show = Anzeigen
antilia-crud-groups-rows =
    { $count ->
        [one] Eine Zeile
       *[other] { $count } Zeilen
    }
antilia-crud-groups-empty = Keine Datensätze zum Gruppieren.
antilia-question-confirm = Bestätigen
antilia-question-cancel = Abbrechen
