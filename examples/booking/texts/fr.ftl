# The application's texts in French: the names of the choices, the summary's, and the messages of the
# checks, which the labels of page.ftl complete.

booked = Réservation faite.

## The summary of what is booked.

nothing-booked = Rien pour l’instant.
summary-with = avec { $names }
summary-from = pays : { $country }
summary-room = chambre : { $room }
summary-arriving = arrivée le { DATETIME($date, dateStyle: "long") }
summary-pickup = prise en charge le { $when }
summary-extras = suppléments : { $extras }
summary-wishes = souhaits : { $wishes }

## The choices: the countries by continent, the rooms, the extras and the wishes suggested.

continent-america = Amérique
continent-europe = Europe
continent-asia = Asie
country-AR = Argentine
country-CR = Costa Rica
country-PA = Panama
country-DE = Allemagne
country-ES = Espagne
country-FR = France
country-JP = Japon
country-KR = Corée
room-garden = Chambre côté jardin
room-sea = Suite vue mer
room-attic = Mansarde
extra-breakfast = Petit-déjeuner
extra-parking = Parking
extra-late-check-out = Départ tardif
extra-spa = Spa
extra-airport-transfer = Transfert aéroport
wish-quiet-room = Chambre calme
wish-high-floor = Étage élevé
wish-sea-view = Vue sur la mer
wish-extra-pillows = Oreillers supplémentaires
wish-crib = Lit bébé
wish-vegan-breakfast = Petit-déjeuner végan

## The messages of the checks, with the label of their field.

required = Indiquez { $label }.
not-a-choice = Choisissez { $label } parmi les choix proposés.
not-a-date = Indiquez { $label } sous forme de date, par exemple 2026-12-31.
not-a-date-time = Indiquez { $label } sous forme de date et d’heure, par exemple 2026-12-31T14:30.
too-small = Pour { $label }, le minimum est { $min }.
too-long = Au plus { $max } { $max ->
        [one] caractère
       *[other] caractères
    } pour { $label }.
