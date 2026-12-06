# The application's texts in English: the page's description, what its labels say, the choices of the sign-up
# form and the handlers' messages.

description = Rust on the web: two sessions of a workshop, a seat reserved in a click

## What the page says of the seats and of the last reservation.

nothing-reserved = No seat reserved yet.
seat = A seat is yours in the { $session ->
        [morning] morning
       *[afternoon] afternoon
    } session.
reserved = { seat } The reminder goes the day before, at 9:00 the workshop's time.
reserved-in-zone = { seat } The reminder goes the day before, at 9:00 your time, { $zone }.
seats-left = { $left ->
        [one] seat left
       *[other] seats left
    }

## What the browser told of itself.

browser-yet = Your browser has told nothing of itself yet.
browser-nothing = Your browser told nothing of itself.
browser-told = Your browser told of { $parts }.
browser-zone = the time zone { $zone }
browser-language = the language { $language }
browser-languages = the languages { $all } and { $last }
browser-window = a window of { $width } × { $height }
browser-screen = a screen of { $width } × { $height }
browser-dark = a dark scheme
browser-light = a light scheme

## The sign-up form's choices, what its note has left, and its thanks.

level-new = New to it
level-some = Some Rust
level-seasoned = Seasoned
topic-ownership = Ownership
topic-async = Async
topic-web = Web pages
topic-testing = Testing
characters-left = { $left ->
        [one] 1 character left
       *[other] { $left } characters left
    }
thanks = Thank you, { $name }: see you at the workshop. Your topics: { $topics }.
