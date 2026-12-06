# The application's texts in French: who the visitor is, how the changes come, the tasks, and what the
# others did.

you-are = Vous êtes { $name }.
open-as = L’ouvrir en tant que { $name }
over-events = Les changements arrivent par des événements envoyés par le serveur, et la page envoie les siens par Ajax.
over-websocket = Les changements arrivent par un WebSocket, par lequel la page envoie aussi les siens.
what-to-do = Qu’y a-t-il à faire ?

## The tasks.

tasks-summary = { $count ->
        [one] { $count } tâche
       *[other] { $count } tâches
    }, { $done ->
        [one] { $done } terminée
       *[other] { $done } terminées
    }
by = par { $name }
mark-done = Terminée
mark-not-done = À faire

## What another visitor did, in a notification.

news-added = { $by } a ajouté « { $text } ».
news-done = { $by } a terminé « { $text } ».
news-reopened = { $by } a rouvert « { $text } ».
news-removed = { $by } a supprimé « { $text } ».
