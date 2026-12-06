# The application's texts in English: the tables' headers, buttons and filter, and what the pages say.

## The tables' headers, their rows' button and the filter's placeholder.

name = Name
city = City
number = Number
actions = Actions
greet = Greet
search = Name or city

## What the pages say: the footer, the greeting and the export.

footer = { $count ->
        [one] 1 person
       *[other] { $count } people
    }
hello = Hello, { $name }!
nobody-greeted = Nobody greeted yet.
exported = Exported { $count ->
        [one] 1 person
       *[other] { $count } people
    } to { $file }.
export-failed = The export failed: { $reason }
