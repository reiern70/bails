page-title = CRUD · Bails Widgets (BW)

# The texts of crud.html in English.

# The line above the panel: what the user changed since opening the page, as the panel announced it.
changes = { $changes ->
    [0] You have not changed any product since you opened the page.
   *[other] Since you opened the page: added { $added }, saved { $saved }, deleted { $deleted }.
}

# The columns' headers, and the fields' labels in the template.
name = Name
category = Category
price = Price
added = Date added

# The fields' labels in the form's messages.
products-edit-form-fields-name-label = Name
products-edit-form-fields-price-label = Price
products-edit-form-fields-category-label = Category
products-edit-form-fields-added-label = Date added

# The panel's dialogs, worded for products.
antilia-crud-new-title = New product
antilia-crud-edit-title = Edit product
antilia-crud-delete-title = Delete product

# The messages of the form's checks, worded for the shop.
required = { $label } is required.
not-a-number = { $label } must be a number, such as { $example }.
out-of-range = { $label } must be between { $min } and { $max }.
cents = { $label } can have at most two decimals.
not-a-date = { $label } must be a date, such as 2026-12-31.
not-a-choice = { $label } must be one of the choices.
toy-too-expensive = A toy costs at most { $max }.
