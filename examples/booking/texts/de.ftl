# The application's texts in German: the names of the choices, the summary's, and the messages of the
# checks, which the labels of page.ftl complete.

booked = Gebucht.

## The summary of what is booked.

nothing-booked = Noch nichts.
summary-with = mit { $names }
summary-from = aus { $country }
summary-room = Zimmer: { $room }
summary-arriving = Ankunft am { DATETIME($date, dateStyle: "long") }
summary-pickup = Abholung am { $when }
summary-extras = Extras: { $extras }
summary-wishes = Wünsche: { $wishes }

## The choices: the countries by continent, the rooms, the extras and the wishes suggested.

continent-america = Amerika
continent-europe = Europa
continent-asia = Asien
country-AR = Argentinien
country-CR = Costa Rica
country-PA = Panama
country-DE = Deutschland
country-ES = Spanien
country-FR = Frankreich
country-JP = Japan
country-KR = Korea
room-garden = Gartenzimmer
room-sea = Suite mit Meerblick
room-attic = Dachzimmer
extra-breakfast = Frühstück
extra-parking = Parkplatz
extra-late-check-out = Später Check-out
extra-spa = Spa
extra-airport-transfer = Flughafentransfer
wish-quiet-room = Ruhiges Zimmer
wish-high-floor = Hohe Etage
wish-sea-view = Meerblick
wish-extra-pillows = Zusätzliche Kissen
wish-crib = Babybett
wish-vegan-breakfast = Veganes Frühstück

## The messages of the checks, with the label of their field.

required = Bitte geben Sie { $label } an.
not-a-choice = Bitte wählen Sie { $label } aus den Vorschlägen.
not-a-date = Bitte geben Sie { $label } als Datum an, etwa 2026-12-31.
not-a-date-time = Bitte geben Sie { $label } als Datum mit Uhrzeit an, etwa 2026-12-31T14:30.
too-small = Für { $label } ist das Minimum { $min }.
too-long = Höchstens { $max } Zeichen für { $label }.
