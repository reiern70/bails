page-title = CRUD · Bails Widgets (BW)

# The texts of crud.html in English.

# The line above the tabs: what the user changed since opening the page, as the panels announced it.
changes = { $changes ->
    [0] You have not changed anything since you opened the page.
   *[other] Since you opened the page: added { $added }, saved { $saved }, deleted { $deleted }.
}

# The tabs.
tabs-users = Users
tabs-orders = Orders
tabs-products = Products

# The columns' headers, and the fields' labels in the template.
name = Name
email = E-mail
customer = User
product = Product
quantity = Quantity
category = Category
price = Price
added = Date added
added-year = Year added
price-cents = Price in cents
warehouse = Warehouse
city = City

# The pluses that open a dialog over the form, which creates the record.
new-customer = New user
new-product = New product
new-warehouse = New warehouse

# The fields' labels in the forms' messages.
tabs-users-crud-edit-form-fields-name-label = Name
tabs-users-crud-edit-form-fields-email-label = E-mail
new_customer-edit-form-fields-name-label = Name
new_customer-edit-form-fields-email-label = E-mail
tabs-orders-crud-edit-form-fields-customer-label = User
tabs-orders-crud-edit-form-fields-product-label = Product
tabs-orders-crud-edit-form-fields-quantity-label = Quantity
tabs-products-crud-edit-form-fields-name-label = Name
tabs-products-crud-edit-form-fields-price-label = Price
tabs-products-crud-edit-form-fields-category-label = Category
tabs-products-crud-edit-form-fields-added-label = Date added
tabs-products-crud-edit-form-fields-warehouse-label = Warehouse
new_product-edit-form-fields-name-label = Name
new_product-edit-form-fields-price-label = Price
new_product-edit-form-fields-category-label = Category
new_product-edit-form-fields-added-label = Date added
new_product-edit-form-fields-warehouse-label = Warehouse
new_warehouse-edit-form-fields-name-label = Name
new_warehouse-edit-form-fields-city-label = City

# The panels' dialogs, worded for their records.
tabs-users-crud-edit-title-antilia-crud-new-title = New user
tabs-users-crud-edit-title-antilia-crud-edit-title = Edit user
tabs-users-crud-delete-antilia-crud-delete-title = Delete user
tabs-orders-crud-edit-title-antilia-crud-new-title = New order
tabs-orders-crud-edit-title-antilia-crud-edit-title = Edit order
tabs-orders-crud-delete-antilia-crud-delete-title = Delete order
tabs-products-crud-edit-title-antilia-crud-new-title = New product
tabs-products-crud-edit-title-antilia-crud-edit-title = Edit product
tabs-products-crud-delete-antilia-crud-delete-title = Delete product
new_customer-edit-title-antilia-crud-new-title = New user
new_product-edit-title-antilia-crud-new-title = New product
new_warehouse-edit-title-antilia-crud-new-title = New warehouse

# The messages of the form's checks, worded for the shop.
required = { $label } is required.
not-a-number = { $label } must be a number, such as { $example }.
out-of-range = { $label } must be between { $min } and { $max }.
cents = { $label } can have at most two decimals.
not-a-date = { $label } must be a date, such as 2026-12-31.
not-a-choice = { $label } must be one of the choices.
toy-too-expensive = A toy costs at most { $max }.
