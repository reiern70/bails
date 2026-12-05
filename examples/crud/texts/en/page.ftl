# The texts of page.html in English.

title = Products
footer = An example of Bails: the products are kept in SQLite, in memory.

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
