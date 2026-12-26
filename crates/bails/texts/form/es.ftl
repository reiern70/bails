### The messages of Bails' built-in validators and converters in Spanish, which an application adds to its own with
### `Texts::builder().form_texts(&["es"])`. { $label } is the field's label, and the bounds, { $min } and
### { $max }, are numbers of characters in the lengths' messages.

already-sent = Este formulario ya se envió. Revíselo antes de enviarlo de nuevo.
form-too-large = Este formulario admite { $size } de texto como máximo: acórtelo.
form-files-too-large = Este formulario admite { $size } de archivos en total como máximo.
form-too-many-files = Este formulario admite { $count } { $count ->
    [one] archivo
   *[other] archivos
} como máximo.
required = Falta «{ $label }».
not-a-number = «{ $label }» debe ser un número.
not-an-integer = «{ $label }» debe ser un número entero.
not-a-boolean = «{ $label }» debe ser true o false.
not-a-character = «{ $label }» debe ser un solo carácter.
not-a-date = «{ $label }» debe ser una fecha, como 2026-12-31.
not-a-time = «{ $label }» debe ser una hora, como 14:30.
not-a-date-time = «{ $label }» debe ser una fecha y una hora, como 2026-12-31T14:30.
not-a-uuid = «{ $label }» debe ser un UUID, como 67e55044-10b1-426f-9247-bb680e5fe0c8.
not-in-mask = «{ $label }» debe escribirse como { $example }.
not-json = «{ $label }» debe ser JSON, y deja de serlo en la línea { $line }, columna { $column }.
not-a-choice = «{ $label }» debe ser una de las opciones.
empty-choice = Elija una opción
too-short = «{ $label }» debe tener al menos { $min } { $min ->
    [one] carácter
   *[other] caracteres
}.
too-long = «{ $label }» debe tener como máximo { $max } { $max ->
    [one] carácter
   *[other] caracteres
}.
length-out-of-range = «{ $label }» debe tener entre { $min } y { $max } caracteres.
too-few = «{ $label }» requiere al menos { $min } { $min ->
    [one] opción
   *[other] opciones
}.
too-many = «{ $label }» admite como máximo { $max } { $max ->
    [one] opción
   *[other] opciones
}.
count-out-of-range = «{ $label }» requiere entre { $min } y { $max } opciones.
too-small = «{ $label }» debe ser como mínimo { $min }.
too-large = «{ $label }» debe ser como máximo { $max }.
out-of-range = «{ $label }» debe estar entre { $min } y { $max }.
not-more-than = «{ $label }» debe ser mayor que { $min }.
not-less-than = «{ $label }» debe ser menor que { $max }.
off-step = «{ $label }» debe ir de { $step } en { $step } desde { $min }.
not-one-of = «{ $label }» debe ser uno de estos: { $values }.
too-many-digits = «{ $label }» admite como máximo { $whole } cifras antes del separador decimal y { $decimals } después.
no-match = «{ $label }» no tiene la forma esperada.
not-an-email = «{ $label }» debe ser una dirección de correo electrónico, como name@example.com.
not-a-url = «{ $label }» debe ser una dirección web, como https://example.com.
not-a-card-number = «{ $label }» debe ser un número de tarjeta válido.
not-equal = «{ $label }» debe coincidir con «{ $other }».
not-the-same = «{ $label }» debe coincidir con el campo que repite.
input-not-kept = El formulario contenía demasiado para conservar «{ $label }»: vuelva a escribir este campo.
