### The messages of Bails' file fields (#177) in English, which an application adds to its own with
### `Texts::builder().file_texts(&["en"])`; they are Bails' default messages too. { $label } is the field's label,
### { $file } a file's name as the browser told it, cleaned to be shown, { $size } a size, as 2 MB, and { $count } a
### number of files.

file-too-large = { $label } takes files of at most { $size }: { $file } is larger.
files-too-large = { $label } takes at most { $size } of files together.
too-many-files = { $label } takes at most { $count } { $count ->
    [one] file
   *[other] files
}.
file-wrong-type = { $label } does not take files of the kind of { $file }.
# A file sent by a page older than its session, or whose field's limits were changed in the browser.
file-grant = { $label } cannot take the file from this page: reload the page and choose the file again.
file-no-room = { $label } cannot take the file now: the server has no room for it. Try again later.
