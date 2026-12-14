page-title = CRUD · Bails Widgets (BW)

# The texts of crud.html in Spanish.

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

# The messages of the form's checks, worded for the shop.
required = El campo «{ $label }» es obligatorio.
not-a-number = «{ $label }» debe ser un número, como { $example }.
out-of-range = «{ $label }» debe estar entre { $min } y { $max }.
cents = «{ $label }» admite como mucho dos decimales.
not-a-date = «{ $label }» debe ser una fecha, como 2026-12-31.
not-a-choice = «{ $label }» debe ser una de las opciones.
toy-too-expensive = Un juguete cuesta como mucho { $max }.
