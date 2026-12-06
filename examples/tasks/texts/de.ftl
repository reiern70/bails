# The application's texts in German: who the visitor is, how the changes come, the tasks, and what the
# others did.

you-are = Sie sind { $name }.
open-as = Als { $name } öffnen
over-events = Änderungen kommen über Server-Sent Events, und die Seite sendet ihre eigenen per Ajax.
over-websocket = Änderungen kommen über einen WebSocket, über den die Seite auch ihre eigenen sendet.
what-to-do = Was ist zu tun?

## The tasks.

tasks-summary = { $count ->
        [one] { $count } Aufgabe
       *[other] { $count } Aufgaben
    }, { $done } erledigt
by = von { $name }
mark-done = Erledigt
mark-not-done = Offen

## What another visitor did, in a notification.

news-added = { $by } hat „{ $text }“ hinzugefügt.
news-done = { $by } hat „{ $text }“ erledigt.
news-reopened = { $by } hat „{ $text }“ wieder geöffnet.
news-removed = { $by } hat „{ $text }“ entfernt.
