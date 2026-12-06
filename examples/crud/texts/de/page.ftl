# The texts of page.html in German.

title = Produkte
footer = Ein Beispiel für Bails: Die Produkte liegen in SQLite, im Arbeitsspeicher.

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
