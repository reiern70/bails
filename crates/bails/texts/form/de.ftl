### The messages of Bails' built-in validators and converters in German, which an application adds to its own with
### `Texts::builder().form_texts(&["de"])`. { $label } is the field's label, and the bounds, { $min } and
### { $max }, are numbers of characters in the lengths' messages.

already-sent = Dieses Formular wurde bereits gesendet. Prüfen Sie es, bevor Sie es erneut senden.
form-too-large = Dieses Formular nimmt höchstens { $size } Text: Kürzen Sie ihn.
form-files-too-large = Dieses Formular nimmt höchstens { $size } an Dateien zusammen.
form-too-many-files = Dieses Formular nimmt höchstens { $count } { $count ->
    [one] Datei
   *[other] Dateien
}.
required = „{ $label }“ ist ein Pflichtfeld.
not-a-number = „{ $label }“ muss eine Zahl sein.
not-an-integer = „{ $label }“ muss eine ganze Zahl sein.
not-a-boolean = „{ $label }“ muss true oder false sein.
not-a-character = „{ $label }“ muss ein einzelnes Zeichen sein.
not-a-date = „{ $label }“ muss ein Datum sein, etwa 2026-12-31.
not-a-time = „{ $label }“ muss eine Uhrzeit sein, etwa 14:30.
not-a-date-time = „{ $label }“ muss ein Datum mit Uhrzeit sein, etwa 2026-12-31T14:30.
not-a-uuid = „{ $label }“ muss eine UUID sein, etwa 67e55044-10b1-426f-9247-bb680e5fe0c8.
not-in-mask = „{ $label }“ muss in der Form { $example } geschrieben sein.
not-json = „{ $label }“ muss JSON sein, ist es aber ab Zeile { $line }, Spalte { $column } nicht mehr.
not-a-choice = „{ $label }“ muss eine der Auswahlmöglichkeiten sein.
empty-choice = Bitte wählen
too-short = „{ $label }“ muss mindestens { $min } Zeichen lang sein.
too-long = „{ $label }“ darf höchstens { $max } Zeichen lang sein.
length-out-of-range = „{ $label }“ muss zwischen { $min } und { $max } Zeichen lang sein.
too-few = „{ $label }“: Wählen Sie mindestens { $min } aus.
too-many = „{ $label }“: Wählen Sie höchstens { $max } aus.
count-out-of-range = „{ $label }“: Wählen Sie zwischen { $min } und { $max } aus.
too-small = „{ $label }“ muss mindestens { $min } sein.
too-large = „{ $label }“ darf höchstens { $max } sein.
out-of-range = „{ $label }“ muss zwischen { $min } und { $max } liegen.
not-more-than = „{ $label }“ muss größer als { $min } sein.
not-less-than = „{ $label }“ muss kleiner als { $max } sein.
off-step = „{ $label }“ muss ab { $min } in Schritten von { $step } gehen.
not-one-of = „{ $label }“ muss einer dieser Werte sein: { $values }.
too-many-digits = „{ $label }“ darf höchstens { $whole } Stellen vor und { $decimals } nach dem Komma haben.
no-match = „{ $label }“ hat nicht die erwartete Form.
not-an-email = „{ $label }“ muss eine E-Mail-Adresse sein, etwa name@example.com.
not-a-url = „{ $label }“ muss eine Webadresse sein, etwa https://example.com.
not-a-card-number = „{ $label }“ muss eine gültige Kartennummer sein.
not-equal = „{ $label }“ muss mit „{ $other }“ übereinstimmen.
not-the-same = „{ $label }“ muss mit dem Feld übereinstimmen, das es wiederholt.
input-not-kept = Das Formular enthielt zu viel, um „{ $label }“ zu behalten: Füllen Sie dieses Feld erneut aus.
