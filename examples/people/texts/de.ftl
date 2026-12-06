# The application's texts in German: the tables' headers, buttons and filter, and what the pages say.

## The tables' headers, their rows' button and the filter's placeholder.

name = Name
city = Stadt
number = Nummer
actions = Aktionen
greet = Grüßen
search = Name oder Stadt

## What the pages say: the footer, the greeting and the export.

footer = { $count ->
        [one] 1 Person
       *[other] { $count } Personen
    }
hello = Hallo, { $name }!
nobody-greeted = Noch niemand wurde gegrüßt.
exported = { $count ->
        [one] 1 Person
       *[other] { $count } Personen
    } nach { $file } exportiert.
export-failed = Der Export ist fehlgeschlagen: { $reason }
