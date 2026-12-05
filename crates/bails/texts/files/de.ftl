### The messages of Bails' file fields (#177) in German, which an application adds to its own with
### `Texts::builder().file_texts(&["de"])`. { $label } is the field's label, { $file } a file's name as the browser
### told it, cleaned to be shown, { $size } a size, as 2 MB, and { $count } a number of files.

file-too-large = { $label } nimmt Dateien von höchstens { $size }: { $file } ist größer.
files-too-large = { $label } nimmt höchstens { $size } an Dateien zusammen.
too-many-files = { $label } nimmt höchstens { $count } { $count ->
    [one] Datei
   *[other] Dateien
}.
file-wrong-type = { $label } nimmt keine Dateien von der Art von { $file }.
# A file sent by a page older than its session, or whose field's limits were changed in the browser.
file-grant = { $label } kann die Datei von dieser Seite nicht nehmen: Laden Sie die Seite neu und wählen Sie die Datei erneut.
file-no-room = { $label } kann die Datei jetzt nicht nehmen: Der Server hat keinen Platz dafür. Versuchen Sie es später erneut.
