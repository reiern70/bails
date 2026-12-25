### The messages of Bails' built-in validators and converters in English, which an application adds to its own with
### `Texts::builder().form_texts(&["en"])`; they are Bails' default messages too. { $label } is the field's label, and the bounds, { $min } and
### { $max }, are numbers of characters in the lengths' messages.

already-sent = This form was already sent. Check it before you send it again.
form-too-large = This form takes at most { $size } of text: shorten it.
form-files-too-large = This form takes at most { $size } of files together.
form-too-many-files = This form takes at most { $count } { $count ->
    [one] file
   *[other] files
}.
required = { $label } is required.
not-a-number = { $label } must be a number.
not-an-integer = { $label } must be a whole number.
not-a-boolean = { $label } must be true or false.
not-a-character = { $label } must be a single character.
not-a-date = { $label } must be a date, such as 2026-12-31.
not-a-time = { $label } must be a time, such as 14:30.
not-a-date-time = { $label } must be a date and a time, such as 2026-12-31T14:30.
not-a-uuid = { $label } must be a UUID, such as 67e55044-10b1-426f-9247-bb680e5fe0c8.
not-in-mask = { $label } must be written as { $example }.
not-json = { $label } must be JSON, which it stops being at line { $line }, column { $column }.
not-a-choice = { $label } must be one of the choices.
empty-choice = Choose one
too-short = { $label } must be at least { $min } { $min ->
    [one] character
   *[other] characters
} long.
too-long = { $label } must be at most { $max } { $max ->
    [one] character
   *[other] characters
} long.
length-out-of-range = { $label } must be between { $min } and { $max } characters long.
too-few = { $label } takes at least { $min } { $min ->
    [one] choice
   *[other] choices
}.
too-many = { $label } takes at most { $max } { $max ->
    [one] choice
   *[other] choices
}.
count-out-of-range = { $label } takes between { $min } and { $max } choices.
too-small = { $label } must be at least { $min }.
too-large = { $label } must be at most { $max }.
out-of-range = { $label } must be between { $min } and { $max }.
not-more-than = { $label } must be more than { $min }.
not-less-than = { $label } must be less than { $max }.
off-step = { $label } must go in steps of { $step } from { $min }.
not-one-of = { $label } must be one of these: { $values }.
too-many-digits = { $label } takes at most { $whole } digits before the decimal point and { $decimals } after it.
no-match = { $label } is not in the expected form.
not-an-email = { $label } must be an email address, such as name@example.com.
not-a-url = { $label } must be a web address, such as https://example.com.
not-a-card-number = { $label } must be a valid card number.
not-equal = { $label } must be the same as { $other }.
not-the-same = { $label } must match the field it repeats.
input-not-kept = { $label } could not be kept, as the form held too much: type it again.
