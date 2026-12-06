# The application's texts in Spanish: the names of the choices, the summary's, and the messages of the
# checks, which the labels of page.ftl complete.

booked = Reserva hecha.

## The summary of what is booked.

nothing-booked = Nada todavía.
summary-with = con { $names }
summary-from = de { $country }
summary-room = habitación: { $room }
summary-arriving = llega el { DATETIME($date, dateStyle: "long") }
summary-pickup = recogida el { $when }
summary-extras = extras: { $extras }
summary-wishes = deseos: { $wishes }

## The choices: the countries by continent, the rooms, the extras and the wishes suggested.

continent-america = América
continent-europe = Europa
continent-asia = Asia
country-AR = Argentina
country-CR = Costa Rica
country-PA = Panamá
country-DE = Alemania
country-ES = España
country-FR = Francia
country-JP = Japón
country-KR = Corea
room-garden = Habitación del jardín
room-sea = Suite con vista al mar
room-attic = Ático
extra-breakfast = Desayuno
extra-parking = Aparcamiento
extra-late-check-out = Salida tardía
extra-spa = Spa
extra-airport-transfer = Traslado al aeropuerto
wish-quiet-room = Habitación tranquila
wish-high-floor = Piso alto
wish-sea-view = Vista al mar
wish-extra-pillows = Almohadas extra
wish-crib = Cuna
wish-vegan-breakfast = Desayuno vegano

## The messages of the checks, with the label of their field.

required = Falta { $label }.
not-a-choice = Elija { $label } entre las opciones.
not-a-date = Escriba { $label } como una fecha, por ejemplo 2026-12-31.
not-a-date-time = Escriba { $label } como una fecha y una hora, por ejemplo 2026-12-31T14:30.
too-small = Para { $label }, lo mínimo es { $min }.
too-long = Como mucho { $max } { $max ->
        [one] carácter
       *[other] caracteres
    } para { $label }.
