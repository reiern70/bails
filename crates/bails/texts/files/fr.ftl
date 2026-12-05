### The messages of Bails' file fields (#177) in French, which an application adds to its own with
### `Texts::builder().file_texts(&["fr"])`. { $label } is the field's label, { $file } a file's name as the browser
### told it, cleaned to be shown, { $size } a size, as 2 MB, and { $count } a number of files.

file-too-large = { $label } accepte des fichiers de { $size } au plus : { $file } est plus volumineux.
files-too-large = { $label } accepte { $size } de fichiers au total au plus.
too-many-files = { $label } accepte { $count } { $count ->
    [one] fichier
   *[other] fichiers
} au plus.
file-wrong-type = { $label } n’accepte pas les fichiers du type de { $file }.
# A file sent by a page older than its session, or whose field's limits were changed in the browser.
file-grant = { $label } ne peut pas recevoir le fichier depuis cette page : rechargez-la et choisissez à nouveau le fichier.
file-no-room = { $label } ne peut pas recevoir le fichier maintenant : le serveur manque de place. Réessayez plus tard.
