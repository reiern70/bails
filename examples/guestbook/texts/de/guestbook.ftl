# The texts of guestbook.html in German.

title = Gästebuch
count =
    { $count ->
        [one] Ein Eintrag
       *[other] { $count } Einträge
    }
empty = Noch hat niemand geschrieben.
remove = Entfernen
newer = Neuere
older = Ältere
position = Seite { $page } von { $pages }
download = Die Einträge als JSON herunterladen

form-name-label = Name
form-message-label = Nachricht
form-name-required = Bitte geben Sie Ihren Namen ein.
form-message-required = Bitte schreiben Sie eine Nachricht.
sign = Ins Gästebuch eintragen
thanks = Danke für Ihren Eintrag, { $name }!
