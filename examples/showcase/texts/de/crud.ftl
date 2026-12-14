page-title = CRUD · Bails Widgets (BW)

# The texts of crud.html in German.

# The line above the panel: what the user changed since opening the page, as the panel announced it.
changes = { $changes ->
    [0] Sie haben seit dem Öffnen der Seite kein Produkt geändert.
   *[other] Seit dem Öffnen der Seite: { $added } hinzugefügt, { $saved } gespeichert, { $deleted } gelöscht.
}

# The columns' headers, and the fields' labels in the template.
name = Name
category = Kategorie
price = Preis
added = Hinzugefügt am

# The fields' labels in the form's messages.
products-edit-form-fields-name-label = Name
products-edit-form-fields-price-label = Preis
products-edit-form-fields-category-label = Kategorie
products-edit-form-fields-added-label = Hinzugefügt am

# The panel's dialogs, worded for products.
antilia-crud-new-title = Neues Produkt
antilia-crud-edit-title = Produkt bearbeiten
antilia-crud-delete-title = Produkt löschen

# The messages of the form's checks, worded for the shop.
required = „{ $label }“ ist ein Pflichtfeld.
not-a-number = „{ $label }“ muss eine Zahl sein, etwa { $example }.
out-of-range = „{ $label }“ muss zwischen { $min } und { $max } liegen.
cents = „{ $label }“ darf höchstens zwei Nachkommastellen haben.
not-a-date = „{ $label }“ muss ein Datum sein, etwa 2026-12-31.
not-a-choice = „{ $label }“ muss eine der Auswahlmöglichkeiten sein.
toy-too-expensive = Ein Spielzeug kostet höchstens { $max }.
