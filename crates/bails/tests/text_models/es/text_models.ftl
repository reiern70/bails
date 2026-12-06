# The texts of text_models.html in Spanish.

count =
    { $count ->
        [one] Una entrada
       *[other] { $count } entradas
    }
form-count-count =
    { $count ->
        [one] Una entrada en el formulario de { -brand }
       *[other] { $count } entradas en el formulario de { -brand }
    }
save = Guardar { $count }
remove-hint = Quitar las entradas de { $name }
hint = Una pista
whose = de { $name }
rows-name-row = Fila de { $name }
greeting = ¡Hola, { $name }!
