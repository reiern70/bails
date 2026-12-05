### The messages of Bails' file fields (#177) in Spanish, which an application adds to its own with
### `Texts::builder().file_texts(&["es"])`. { $label } is the field's label, { $file } a file's name as the browser
### told it, cleaned to be shown, { $size } a size, as 2 MB, and { $count } a number of files.

file-too-large = { $label } admite archivos de { $size } como máximo: { $file } es más grande.
files-too-large = { $label } admite { $size } de archivos en total como máximo.
too-many-files = { $label } admite { $count } { $count ->
    [one] archivo
   *[other] archivos
} como máximo.
file-wrong-type = { $label } no admite archivos del tipo de { $file }.
# A file sent by a page older than its session, or whose field's limits were changed in the browser.
file-grant = { $label } no puede recibir el archivo desde esta página: recárguela y vuelva a elegir el archivo.
file-no-room = { $label } no puede recibir el archivo ahora: el servidor no tiene espacio. Inténtelo más tarde.
