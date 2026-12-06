# The application's texts in English: the names of the choices, the summary's, and the messages of the
# checks, which the labels of page.ftl complete.

booked = Booked.

## The summary of what is booked.

nothing-booked = Nothing yet.
summary-with = with { $names }
summary-from = from { $country }
summary-room = in the { $room }
summary-arriving = arriving { DATETIME($date, dateStyle: "long") }
summary-pickup = picked up { $when }
summary-extras = extras: { $extras }
summary-wishes = wishes: { $wishes }

## The choices: the countries by continent, the rooms, the extras and the wishes suggested.

continent-america = America
continent-europe = Europe
continent-asia = Asia
country-AR = Argentina
country-CR = Costa Rica
country-PA = Panama
country-DE = Germany
country-ES = Spain
country-FR = France
country-JP = Japan
country-KR = Korea
room-garden = Garden room
room-sea = Sea suite
room-attic = Attic
extra-breakfast = Breakfast
extra-parking = Parking
extra-late-check-out = Late check-out
extra-spa = Spa
extra-airport-transfer = Airport transfer
wish-quiet-room = Quiet room
wish-high-floor = High floor
wish-sea-view = Sea view
wish-extra-pillows = Extra pillows
wish-crib = Crib
wish-vegan-breakfast = Vegan breakfast

## The messages of the checks, with the label of their field.

required = { $label } is required.
not-a-choice = { $label } must be one of the choices.
not-a-date = { $label } must be a date, such as 2026-12-31.
not-a-date-time = { $label } must be a date and a time, such as 2026-12-31T14:30.
too-small = { $label } must be at least { $min }.
too-long = { $label } must be at most { $max } { $max ->
        [one] character
       *[other] characters
    } long.
