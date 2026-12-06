# The application's texts in English: who the visitor is, how the changes come, the tasks, and what the
# others did.

you-are = You are { $name }.
open-as = Open it as { $name }
over-events = Changes come over server-sent events, and the page sends its own by Ajax.
over-websocket = Changes come over a WebSocket, over which the page sends its own too.
what-to-do = What is there to do?

## The tasks.

tasks-summary = { $count ->
        [one] { $count } task
       *[other] { $count } tasks
    }, { $done } done
by = by { $name }
mark-done = Done
mark-not-done = Not done

## What another visitor did, in a notification.

news-added = { $by } added «{ $text }».
news-done = { $by } finished «{ $text }».
news-reopened = { $by } reopened «{ $text }».
news-removed = { $by } removed «{ $text }».
