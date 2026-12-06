# The application's texts in French: the page's description, what its labels say, the choices of the sign-up
# form and the handlers' messages.

description = Rust sur le web : deux séances d’un atelier, une place réservée en un clic

## What the page says of the seats and of the last reservation.

nothing-reserved = Aucune place réservée pour l’instant.
seat = Une place vous attend à la séance { $session ->
        [morning] du matin
       *[afternoon] de l’après-midi
    }.
reserved = { seat } Le rappel part la veille à 9 h, heure de l’atelier.
reserved-in-zone = { seat } Le rappel part la veille à 9 h, à votre heure ({ $zone }).
seats-left = { $left ->
        [one] place libre
       *[other] places libres
    }

## What the browser told of itself.

browser-yet = Votre navigateur n’a encore rien dit de lui-même.
browser-nothing = Votre navigateur n’a rien dit de lui-même.
browser-told = Votre navigateur a indiqué { $parts }.
browser-zone = le fuseau horaire { $zone }
browser-language = la langue { $language }
browser-languages = les langues { $all } et { $last }
browser-window = une fenêtre de { $width } × { $height }
browser-screen = un écran de { $width } × { $height }
browser-dark = un thème sombre
browser-light = un thème clair

## The sign-up form's choices, what its note has left, and its thanks.

level-new = Je débute
level-some = Un peu de Rust
level-seasoned = Confirmé
topic-ownership = Possession
topic-async = Asynchrone
topic-web = Pages web
topic-testing = Tests
characters-left = { $left ->
        [one] { $left } caractère restant
       *[other] { $left } caractères restants
    }
thanks = Merci, { $name } : à bientôt à l’atelier. Vos sujets : { $topics }.
