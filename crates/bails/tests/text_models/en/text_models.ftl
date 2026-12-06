# The texts of text_models.html in English.

count =
    { $count ->
        [one] One entry
       *[other] { $count } entries
    }
form-count-count =
    { $count ->
        [one] One entry in { -brand }'s form
       *[other] { $count } entries in { -brand }'s form
    }
save = Save { $count }
remove-hint = Remove the entries of { $name }
hint = A hint
whose = { $name }'s
rows-name-row = Row of { $name }
greeting = Hello, { $name }!
