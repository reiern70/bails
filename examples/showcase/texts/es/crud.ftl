page-title = CRUD · Bails Widgets (BW)

# The texts of crud.html in Spanish.

# The line above the tabs: what the user changed since opening the page, as the panels announced it.
changes = { $changes ->
    [0] No ha cambiado nada desde que abrió la página.
   *[other] Desde que abrió la página: añadidos { $added }, guardados { $saved }, eliminados { $deleted }.
}

# The tabs.
tabs-users = Usuarios
tabs-orders = Pedidos
tabs-products = Productos

# The columns' headers, and the fields' labels in the template.
name = Nombre
email = Correo electrónico
customer = Usuario
product = Producto
quantity = Cantidad
category = Categoría
price = Precio
added = Fecha de alta
added-year = Año de alta
price-cents = Precio en céntimos
warehouse = Almacén
city = Ciudad

# The pluses that open a dialog over the form, which creates the record.
new-customer = Nuevo usuario
new-product = Nuevo producto
new-warehouse = Nuevo almacén

# The fields' labels in the forms' messages.
tabs-users-crud-edit-form-fields-name-label = Nombre
tabs-users-crud-edit-form-fields-email-label = Correo electrónico
new_customer-edit-form-fields-name-label = Nombre
new_customer-edit-form-fields-email-label = Correo electrónico
tabs-orders-crud-edit-form-fields-customer-label = Usuario
tabs-orders-crud-edit-form-fields-product-label = Producto
tabs-orders-crud-edit-form-fields-quantity-label = Cantidad
tabs-products-crud-edit-form-fields-name-label = Nombre
tabs-products-crud-edit-form-fields-price-label = Precio
tabs-products-crud-edit-form-fields-category-label = Categoría
tabs-products-crud-edit-form-fields-added-label = Fecha de alta
tabs-products-crud-edit-form-fields-warehouse-label = Almacén
new_product-edit-form-fields-name-label = Nombre
new_product-edit-form-fields-price-label = Precio
new_product-edit-form-fields-category-label = Categoría
new_product-edit-form-fields-added-label = Fecha de alta
new_product-edit-form-fields-warehouse-label = Almacén
new_warehouse-edit-form-fields-name-label = Nombre
new_warehouse-edit-form-fields-city-label = Ciudad

# The panels' dialogs, worded for their records.
tabs-users-crud-edit-title-antilia-crud-new-title = Nuevo usuario
tabs-users-crud-edit-title-antilia-crud-edit-title = Editar usuario
tabs-users-crud-delete-antilia-crud-delete-title = Eliminar usuario
tabs-orders-crud-edit-title-antilia-crud-new-title = Nuevo pedido
tabs-orders-crud-edit-title-antilia-crud-edit-title = Editar pedido
tabs-orders-crud-delete-antilia-crud-delete-title = Eliminar pedido
tabs-products-crud-edit-title-antilia-crud-new-title = Nuevo producto
tabs-products-crud-edit-title-antilia-crud-edit-title = Editar producto
tabs-products-crud-delete-antilia-crud-delete-title = Eliminar producto
new_customer-edit-title-antilia-crud-new-title = Nuevo usuario
new_product-edit-title-antilia-crud-new-title = Nuevo producto
new_warehouse-edit-title-antilia-crud-new-title = Nuevo almacén

# The messages of the form's checks, worded for the shop.
required = El campo «{ $label }» es obligatorio.
not-a-number = «{ $label }» debe ser un número, como { $example }.
out-of-range = «{ $label }» debe estar entre { $min } y { $max }.
cents = «{ $label }» admite como mucho dos decimales.
not-a-date = «{ $label }» debe ser una fecha, como 2026-12-31.
not-a-choice = «{ $label }» debe ser una de las opciones.
toy-too-expensive = Un juguete cuesta como mucho { $max }.
