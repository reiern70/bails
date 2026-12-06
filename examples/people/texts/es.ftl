# The application's texts in Spanish: the tables' headers, buttons and filter, and what the pages say.

## The tables' headers, their rows' button and the filter's placeholder.

name = Nombre
city = Ciudad
number = Número
actions = Acciones
greet = Saludar
search = Nombre o ciudad

## What the pages say: the footer, the greeting and the export.

footer = { $count ->
        [one] 1 persona
       *[other] { $count } personas
    }
hello = ¡Hola, { $name }!
nobody-greeted = Aún no ha saludado a nadie.
exported = { $count ->
        [one] 1 persona exportada
       *[other] { $count } personas exportadas
    } a { $file }.
export-failed = La exportación falló: { $reason }
