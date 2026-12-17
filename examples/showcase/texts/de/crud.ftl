page-title = CRUD · Bails Widgets (BW)

# The texts of crud.html in German.

# The line above the tabs: what the user changed since opening the page, as the panels announced it.
changes = { $changes ->
    [0] Sie haben seit dem Öffnen der Seite nichts geändert.
   *[other] Seit dem Öffnen der Seite: { $added } hinzugefügt, { $saved } gespeichert, { $deleted } gelöscht.
}

# The tabs.
tabs-users = Benutzer
tabs-orders = Bestellungen
tabs-products = Produkte

# The columns' headers, and the fields' labels in the template.
name = Name
email = E-Mail
customer = Benutzer
product = Produkt
quantity = Menge
category = Kategorie
price = Preis
added = Hinzugefügt am
added-year = Hinzugefügt im Jahr
price-cents = Preis in Cent
warehouse = Lager
city = Stadt

# The pluses that open a dialog over the form, which creates the record.
new-customer = Neuer Benutzer
new-product = Neues Produkt
new-warehouse = Neues Lager

# The fields' labels in the forms' messages.
tabs-users-crud-edit-form-fields-name-label = Name
tabs-users-crud-edit-form-fields-email-label = E-Mail
new_customer-edit-form-fields-name-label = Name
new_customer-edit-form-fields-email-label = E-Mail
tabs-orders-crud-edit-form-fields-customer-label = Benutzer
tabs-orders-crud-edit-form-fields-product-label = Produkt
tabs-orders-crud-edit-form-fields-quantity-label = Menge
tabs-products-crud-edit-form-fields-name-label = Name
tabs-products-crud-edit-form-fields-price-label = Preis
tabs-products-crud-edit-form-fields-category-label = Kategorie
tabs-products-crud-edit-form-fields-added-label = Hinzugefügt am
tabs-products-crud-edit-form-fields-warehouse-label = Lager
new_product-edit-form-fields-name-label = Name
new_product-edit-form-fields-price-label = Preis
new_product-edit-form-fields-category-label = Kategorie
new_product-edit-form-fields-added-label = Hinzugefügt am
new_product-edit-form-fields-warehouse-label = Lager
new_warehouse-edit-form-fields-name-label = Name
new_warehouse-edit-form-fields-city-label = Stadt

# The panels' dialogs, worded for their records.
tabs-users-crud-edit-title-antilia-crud-new-title = Neuer Benutzer
tabs-users-crud-edit-title-antilia-crud-edit-title = Benutzer bearbeiten
tabs-users-crud-delete-antilia-crud-delete-title = Benutzer löschen
tabs-orders-crud-edit-title-antilia-crud-new-title = Neue Bestellung
tabs-orders-crud-edit-title-antilia-crud-edit-title = Bestellung bearbeiten
tabs-orders-crud-delete-antilia-crud-delete-title = Bestellung löschen
tabs-products-crud-edit-title-antilia-crud-new-title = Neues Produkt
tabs-products-crud-edit-title-antilia-crud-edit-title = Produkt bearbeiten
tabs-products-crud-delete-antilia-crud-delete-title = Produkt löschen
new_customer-edit-title-antilia-crud-new-title = Neuer Benutzer
new_product-edit-title-antilia-crud-new-title = Neues Produkt
new_warehouse-edit-title-antilia-crud-new-title = Neues Lager

# The messages of the form's checks, worded for the shop.
required = „{ $label }“ ist ein Pflichtfeld.
not-a-number = „{ $label }“ muss eine Zahl sein, etwa { $example }.
out-of-range = „{ $label }“ muss zwischen { $min } und { $max } liegen.
cents = „{ $label }“ darf höchstens zwei Nachkommastellen haben.
not-a-date = „{ $label }“ muss ein Datum sein, etwa 2026-12-31.
not-a-choice = „{ $label }“ muss eine der Auswahlmöglichkeiten sein.
toy-too-expensive = Ein Spielzeug kostet höchstens { $max }.
