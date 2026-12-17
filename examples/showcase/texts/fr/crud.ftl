page-title = CRUD · Bails Widgets (BW)

# The texts of crud.html in French.

# The line above the tabs: what the user changed since opening the page, as the panels announced it.
changes = { $changes ->
    [0] Vous n’avez rien modifié depuis l’ouverture de la page.
   *[other] Depuis l’ouverture de la page : { $added } ajouté(s), { $saved } enregistré(s), { $deleted } supprimé(s).
}

# The tabs.
tabs-users = Utilisateurs
tabs-orders = Commandes
tabs-products = Produits

# The columns' headers, and the fields' labels in the template.
name = Nom
email = Courriel
customer = Utilisateur
product = Produit
quantity = Quantité
category = Catégorie
price = Prix
added = Date d’ajout
added-year = Année d’ajout
price-cents = Prix en centimes
warehouse = Entrepôt
city = Ville

# The pluses that open a dialog over the form, which creates the record.
new-customer = Nouvel utilisateur
new-product = Nouveau produit
new-warehouse = Nouvel entrepôt

# The fields' labels in the forms' messages.
tabs-users-crud-edit-form-fields-name-label = Nom
tabs-users-crud-edit-form-fields-email-label = Courriel
new_customer-edit-form-fields-name-label = Nom
new_customer-edit-form-fields-email-label = Courriel
tabs-orders-crud-edit-form-fields-customer-label = Utilisateur
tabs-orders-crud-edit-form-fields-product-label = Produit
tabs-orders-crud-edit-form-fields-quantity-label = Quantité
tabs-products-crud-edit-form-fields-name-label = Nom
tabs-products-crud-edit-form-fields-price-label = Prix
tabs-products-crud-edit-form-fields-category-label = Catégorie
tabs-products-crud-edit-form-fields-added-label = Date d’ajout
tabs-products-crud-edit-form-fields-warehouse-label = Entrepôt
new_product-edit-form-fields-name-label = Nom
new_product-edit-form-fields-price-label = Prix
new_product-edit-form-fields-category-label = Catégorie
new_product-edit-form-fields-added-label = Date d’ajout
new_product-edit-form-fields-warehouse-label = Entrepôt
new_warehouse-edit-form-fields-name-label = Nom
new_warehouse-edit-form-fields-city-label = Ville

# The panels' dialogs, worded for their records.
tabs-users-crud-edit-title-antilia-crud-new-title = Nouvel utilisateur
tabs-users-crud-edit-title-antilia-crud-edit-title = Modifier l’utilisateur
tabs-users-crud-delete-antilia-crud-delete-title = Supprimer l’utilisateur
tabs-orders-crud-edit-title-antilia-crud-new-title = Nouvelle commande
tabs-orders-crud-edit-title-antilia-crud-edit-title = Modifier la commande
tabs-orders-crud-delete-antilia-crud-delete-title = Supprimer la commande
tabs-products-crud-edit-title-antilia-crud-new-title = Nouveau produit
tabs-products-crud-edit-title-antilia-crud-edit-title = Modifier le produit
tabs-products-crud-delete-antilia-crud-delete-title = Supprimer le produit
new_customer-edit-title-antilia-crud-new-title = Nouvel utilisateur
new_product-edit-title-antilia-crud-new-title = Nouveau produit
new_warehouse-edit-title-antilia-crud-new-title = Nouvel entrepôt

# The messages of the form's checks, worded for the shop.
required = Le champ « { $label } » est obligatoire.
not-a-number = « { $label } » doit être un nombre, par exemple { $example }.
out-of-range = « { $label } » doit être compris entre { $min } et { $max }.
cents = « { $label } » admet au plus deux décimales.
not-a-date = « { $label } » doit être une date, par exemple 2026-12-31.
not-a-choice = « { $label } » doit être l’un des choix proposés.
toy-too-expensive = Un jouet coûte au plus { $max }.
