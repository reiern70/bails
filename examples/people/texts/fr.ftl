# The application's texts in French: the tables' headers, buttons and filter, and what the pages say.

## The tables' headers, their rows' button and the filter's placeholder.

name = Nom
city = Ville
number = Numéro
actions = Actions
greet = Saluer
search = Nom ou ville

## What the pages say: the footer, the greeting and the export.

footer = { $count ->
        [one] { $count } personne
       *[other] { $count } personnes
    }
hello = Bonjour, { $name } !
nobody-greeted = Personne n’a encore été salué.
exported = { $count ->
        [one] { $count } personne exportée
       *[other] { $count } personnes exportées
    } dans { $file }.
export-failed = L’export a échoué : { $reason }
