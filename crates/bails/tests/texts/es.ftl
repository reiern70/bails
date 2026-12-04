# The application's texts in Spanish.

-brand = Bails
label = Un texto de { -brand }
items =
    { $count ->
        [one] Un artículo
       *[other] { $count } artículos
    }
