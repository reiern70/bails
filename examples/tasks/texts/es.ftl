# The application's texts in Spanish: who the visitor is, how the changes come, the tasks, and what the
# others did.

you-are = Usted es { $name }.
open-as = Ábrala como { $name }
over-events = Los cambios llegan por eventos enviados por el servidor, y la página envía los suyos por Ajax.
over-websocket = Los cambios llegan por un WebSocket, por el que la página también envía los suyos.
what-to-do = ¿Qué hay que hacer?

## The tasks.

tasks-summary = { $count ->
        [one] { $count } tarea
       *[other] { $count } tareas
    }, { $done ->
        [one] { $done } hecha
       *[other] { $done } hechas
    }
by = de { $name }
mark-done = Hecha
mark-not-done = Pendiente

## What another visitor did, in a notification.

news-added = { $by } añadió «{ $text }».
news-done = { $by } terminó «{ $text }».
news-reopened = { $by } reabrió «{ $text }».
news-removed = { $by } quitó «{ $text }».
