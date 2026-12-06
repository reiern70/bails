# The application's texts in Spanish: the page's description, what its labels say, the choices of the sign-up
# form and the handlers' messages.

description = Rust en la web: dos sesiones de un taller, una plaza reservada con un clic

## What the page says of the seats and of the last reservation.

nothing-reserved = Aún no ha reservado ninguna plaza.
seat = Tiene una plaza en la sesión de la { $session ->
        [morning] mañana
       *[afternoon] tarde
    }.
reserved = { seat } El recordatorio le llega el día anterior a las 9:00, en la hora del taller.
reserved-in-zone = { seat } El recordatorio le llega el día anterior a las 9:00, en su hora ({ $zone }).
seats-left = { $left ->
        [one] plaza libre
       *[other] plazas libres
    }

## What the browser told of itself.

browser-yet = Su navegador aún no ha dicho nada de sí mismo.
browser-nothing = Su navegador no dijo nada de sí mismo.
browser-told = Su navegador indicó { $parts }.
browser-zone = la zona horaria { $zone }
browser-language = el idioma { $language }
browser-languages = los idiomas { $all } y { $last }
browser-window = una ventana de { $width } × { $height }
browser-screen = una pantalla de { $width } × { $height }
browser-dark = un esquema de color oscuro
browser-light = un esquema de color claro

## The sign-up form's choices, what its note has left, and its thanks.

level-new = Empiezo con Rust
level-some = Algo de Rust
level-seasoned = Con experiencia
topic-ownership = Propiedad
topic-async = Asincronía
topic-web = Páginas web
topic-testing = Pruebas
characters-left = { $left ->
        [one] Queda 1 carácter
       *[other] Quedan { $left } caracteres
    }
thanks = Gracias, { $name }: nos vemos en el taller. Sus temas: { $topics }.
