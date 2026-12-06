# The texts of page.html in French.

title = Produits
footer = Un exemple de Bails : les produits sont conservés dans SQLite, en mémoire.

# The line above the panel: what the user changed since opening the page, as the panel announced it.
changes = { $changes ->
    [0] Vous n’avez modifié aucun produit depuis l’ouverture de la page.
   *[other] Depuis l’ouverture de la page : { $added } ajouté(s), { $saved } enregistré(s), { $deleted } supprimé(s).
}

# The columns' headers, and the fields' labels in the template.
name = Nom
category = Catégorie
price = Prix
added = Date d’ajout

# The fields' labels in the form's messages.
products-edit-form-fields-name-label = Nom
products-edit-form-fields-price-label = Prix
products-edit-form-fields-category-label = Catégorie
products-edit-form-fields-added-label = Date d’ajout

# The panel's dialogs, worded for products.
antilia-crud-new-title = Nouveau produit
antilia-crud-edit-title = Modifier le produit
antilia-crud-delete-title = Supprimer le produit
