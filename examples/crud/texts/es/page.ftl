# The texts of page.html in Spanish.

title = Productos
footer = Un ejemplo de Bails: los productos se guardan en SQLite, en memoria.

# The line above the panel: what the user changed since opening the page, as the panel announced it.
changes = { $changes ->
    [0] No ha cambiado ningún producto desde que abrió la página.
   *[other] Desde que abrió la página: añadidos { $added }, guardados { $saved }, eliminados { $deleted }.
}

# The columns' headers, and the fields' labels in the template.
name = Nombre
category = Categoría
price = Precio
added = Fecha de alta

# The fields' labels in the form's messages.
products-edit-form-fields-name-label = Nombre
products-edit-form-fields-price-label = Precio
products-edit-form-fields-category-label = Categoría
products-edit-form-fields-added-label = Fecha de alta

# The panel's dialogs, worded for products.
antilia-crud-new-title = Nuevo producto
antilia-crud-edit-title = Editar producto
antilia-crud-delete-title = Eliminar producto
