# The application's texts in German: what the page says of what the listeners heard, of the sessions
# and of the requests.

sessions-live = { $count ->
    [0] Zurzeit wird keine Sitzung aufbewahrt.
    [one] Zurzeit wird eine Sitzung aufbewahrt.
   *[other] Zurzeit werden { $count } Sitzungen aufbewahrt.
}
signed-in = Sie sind als { $user } angemeldet.
signed-out = Sie sind nicht angemeldet.
answered = { $count ->
    [0] Noch keine Anfrage beantwortet.
    [one] Eine Anfrage beantwortet, seit die Anwendung gestartet ist. Die neueste zuerst:
   *[other] { $count } Anfragen beantwortet, seit die Anwendung gestartet ist. Die letzten, die neueste zuerst:
}
micros = { $micros } µs
outcome-kept = behalten
outcome-refused = abgelehnt
outcome-failed = fehlgeschlagen
outcome-panicked = in Panik
heard-begun = Die Anfrage begann, bevor Bails sie las.
heard-resolved = Bails hat sie aufgelöst: { $what }.
heard-making = Ein neuer Besuch wird gleich die Seite { $page } erstellen.
heard-made = Der Besuch hat Version { $version } erstellt.
heard-reopening = Version { $version } wird gleich wieder angezeigt.
heard-loaded = Version { $version } wurde geöffnet, und ihre Daten geladen.
heard-handling = Das Ereignis { $event } von { $component } wird gleich ausgeführt.
heard-refused = Der Listener der Seiten hat das Ereignis von { $component } abgelehnt.
heard-handled = Sein Handler lief und { $changed ->
    [yes] hat den Zustand der Seite geändert.
   *[no] hat den Zustand der Seite gelassen, wie er war.
}
heard-saved = Version { $version } wurde gespeichert.
heard-render-started-page = Die Seite wird gleich ganz angezeigt.
heard-render-started-ajax = Die Komponenten, die die Antwort aktualisiert, werden gleich angezeigt.
heard-render-finished-page = Die Seite wurde angezeigt.
heard-render-finished-ajax = Die Komponenten wurden angezeigt.
heard-expired = Die verlangte Version war nicht mehr da.
heard-completing = Die Arbeit der Anfrage ist gelungen und wird gleich behalten.
heard-failed = Die Anfrage ist fehlgeschlagen, beantwortet mit { $status }.
for-page = die Seite { $page } unter { $route }
for-event = das Ereignis { $event } von { $component } auf { $page }
for-component-resource = die Ressource { $resource } von { $component } auf { $page }
for-resource = die Ressource { $resource } unter { $route }
for-download = ein Download
for-asset = eine der Dateien von Bails
for-push = der Strom der Pushes der Seite
for-socket = der Socket der Seite
for-csp-report = ein Bericht der Content Security Policy
for-not-found = nichts: dort ist keine Seite
for-other = etwas anderes
