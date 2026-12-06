# The application's texts in German: the page's description, what its labels say, the choices of the sign-up
# form and the handlers' messages.

description = Rust im Web: zwei Termine eines Workshops, ein Platz mit einem Klick reserviert

## What the page says of the seats and of the last reservation.

nothing-reserved = Noch kein Platz reserviert.
seat = Sie haben einen Platz im { $session ->
        [morning] Vormittagstermin
       *[afternoon] Nachmittagstermin
    }.
reserved = { seat } Die Erinnerung kommt am Vortag um 9:00 Uhr, zur Zeit des Workshops.
reserved-in-zone = { seat } Die Erinnerung kommt am Vortag um 9:00 Uhr Ihrer Zeit ({ $zone }).
seats-left = { $left ->
        [one] Platz frei
       *[other] Plätze frei
    }

## What the browser told of itself.

browser-yet = Ihr Browser hat noch nichts über sich verraten.
browser-nothing = Ihr Browser hat nichts über sich verraten.
browser-told = Ihr Browser hat Folgendes verraten: { $parts }.
browser-zone = die Zeitzone { $zone }
browser-language = die Sprache { $language }
browser-languages = die Sprachen { $all } und { $last }
browser-window = ein Fenster von { $width } × { $height }
browser-screen = ein Bildschirm von { $width } × { $height }
browser-dark = ein dunkles Farbschema
browser-light = ein helles Farbschema

## The sign-up form's choices, what its note has left, and its thanks.

level-new = Neu dabei
level-some = Etwas Rust
level-seasoned = Erfahren
topic-ownership = Ownership
topic-async = Async
topic-web = Webseiten
topic-testing = Testen
characters-left = { $left ->
        [one] Noch 1 Zeichen
       *[other] Noch { $left } Zeichen
    }
thanks = Danke, { $name }: bis bald im Workshop. Ihre Themen: { $topics }.
