# The application's texts in English.

-brand = Bails
label = A text of { -brand }
footer = Terms & conditions of { -brand }
items =
    { $count ->
        [one] One item
       *[other] { $count } items
    }
