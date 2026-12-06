# The texts of text_models.html in French.

count =
    { $count ->
        [one] { $count } entrée
       *[other] { $count } entrées
    }
form-count-count =
    { $count ->
        [one] { $count } entrée dans le formulaire de { -brand }
       *[other] { $count } entrées dans le formulaire de { -brand }
    }
save = Enregistrer { $count }
remove-hint = Retirer les entrées de { $name }
hint = Un indice
whose = de { $name }
rows-name-row = Ligne de { $name }
greeting = Bonjour, { $name } !
