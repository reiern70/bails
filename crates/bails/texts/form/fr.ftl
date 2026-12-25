### The messages of Bails' built-in validators and converters in French, which an application adds to its own with
### `Texts::builder().form_texts(&["fr"])`. { $label } is the field's label, and the bounds, { $min } and
### { $max }, are numbers of characters in the lengths' messages.

already-sent = Ce formulaire a déjà été envoyé. Vérifiez-le avant de l’envoyer de nouveau.
form-too-large = Ce formulaire accepte { $size } de texte au plus : raccourcissez-le.
form-files-too-large = Ce formulaire accepte { $size } de fichiers au total au plus.
form-too-many-files = Ce formulaire accepte { $count } { $count ->
    [one] fichier
   *[other] fichiers
} au plus.
required = « { $label } » est obligatoire.
not-a-number = « { $label } » doit être un nombre.
not-an-integer = « { $label } » doit être un nombre entier.
not-a-boolean = « { $label } » doit être true ou false.
not-a-character = « { $label } » doit être un seul caractère.
not-a-date = « { $label } » doit être une date, comme 2026-12-31.
not-a-time = « { $label } » doit être une heure, comme 14:30.
not-a-date-time = « { $label } » doit être une date et une heure, comme 2026-12-31T14:30.
not-a-uuid = « { $label } » doit être un UUID, comme 67e55044-10b1-426f-9247-bb680e5fe0c8.
not-in-mask = « { $label } » doit s’écrire comme { $example }.
not-json = « { $label } » doit être du JSON, et cesse de l’être à la ligne { $line }, colonne { $column }.
not-a-choice = « { $label } » doit être l’un des choix proposés.
empty-choice = Choisissez
too-short = « { $label } » doit comporter au moins { $min } { $min ->
    [one] caractère
   *[other] caractères
}.
too-long = « { $label } » doit comporter au plus { $max } { $max ->
    [one] caractère
   *[other] caractères
}.
length-out-of-range = « { $label } » doit comporter entre { $min } et { $max } caractères.
too-few = « { $label } » demande au moins { $min } choix.
too-many = « { $label } » accepte au plus { $max } choix.
count-out-of-range = « { $label } » demande entre { $min } et { $max } choix.
too-small = « { $label } » doit être au moins { $min }.
too-large = « { $label } » doit être au plus { $max }.
out-of-range = « { $label } » doit être entre { $min } et { $max }.
not-more-than = « { $label } » doit être supérieur à { $min }.
not-less-than = « { $label } » doit être inférieur à { $max }.
off-step = « { $label } » doit aller par pas de { $step } à partir de { $min }.
not-one-of = « { $label } » doit être l’une de ces valeurs : { $values }.
too-many-digits = « { $label } » accepte au plus { $whole } chiffres avant la virgule et { $decimals } après.
no-match = « { $label } » n’a pas la forme attendue.
not-an-email = « { $label } » doit être une adresse e-mail, comme name@example.com.
not-a-url = « { $label } » doit être une adresse web, comme https://example.com.
not-a-card-number = « { $label } » doit être un numéro de carte valide.
not-equal = « { $label } » doit être identique à « { $other } ».
not-the-same = « { $label } » doit être identique au champ qu’il répète.
input-not-kept = Le formulaire contenait trop de données pour conserver « { $label } » : saisissez ce champ à nouveau.
