### The texts of the widgets of Advanced Widgets in French, which an application adds to its own with
### `Texts::builder().widget_texts(&["fr"])`. Each key starts with `antilia-` and the widget's name. They are worded
### as Advanced Widgets words them, and as Wicket does those Advanced Widgets takes from it.

## The copy button (#61).

# What screen readers read once the button copied its text.
antilia-clipboard-copied = Copié

## The data table (#62).

# The rows shown, among those the filter keeps: Wicket's NavigatorLabel.
antilia-table-rows = Affichage de { $from } à { $to } sur { $of }
# Wicket's datatable.no-records-found.
antilia-table-no-rows = Aucun résultat
# The buttons of the pages: Wicket's PagingNavigator.
antilia-table-first = Première page
antilia-table-previous = Page précédente
antilia-table-next = Page suivante
antilia-table-last = Dernière page
antilia-table-select-row = Sélectionner la ligne
antilia-table-select-page = Sélectionner toutes les lignes de cette page

## The drop-down (#64).

antilia-dropdown-placeholder = Choisir…
antilia-dropdown-filter = Filtrer…
antilia-dropdown-no-match = Aucun résultat
antilia-dropdown-more = +{ $count } autres
antilia-dropdown-remove = Retirer { $choice }

## The date picker (#64).

antilia-datepicker-symbols = jj mm aaaa hh mm
antilia-datepicker-open = Choisir une date
antilia-datepicker-open-time = Choisir une date et une heure
antilia-datepicker-previous-month = Mois précédent
antilia-datepicker-next-month = Mois suivant
antilia-datepicker-previous-year = Année précédente
antilia-datepicker-next-year = Année suivante
antilia-datepicker-previous-years = Années précédentes
antilia-datepicker-next-years = Années suivantes
antilia-datepicker-choose-month = Choisir le mois
antilia-datepicker-choose-year = Choisir l’année
antilia-datepicker-today = Aujourd’hui
antilia-datepicker-now = Maintenant
antilia-datepicker-clear = Effacer
antilia-datepicker-close = Fermer
antilia-datepicker-hour = Heure
antilia-datepicker-minute = Minute

## The auto-complete and the chips (#64).

antilia-autocomplete-placeholder = Tapez pour rechercher…
antilia-autocomplete-no-match = Aucun résultat
antilia-autocomplete-searching = Recherche…
antilia-autocomplete-remove = Retirer { $choice }

## The dialog (#63).

# The title of the button closing a dialog, unless its template gives one: Advanced Widgets' Modal.close.
antilia-dialog-close = Fermer

## The notifications (#63), Advanced Widgets' Notifications.*.

# The title of the button closing a notification.
antilia-notifications-close = Fermer
# The name of the stacks, for screen readers.
antilia-notifications-label = Notifications
# The titles of the levels, for the notifications without one of their own, such as the page's feedback messages.
antilia-notifications-success = Succès
antilia-notifications-error = Erreur
antilia-notifications-warning = Avertissement
antilia-notifications-info = Information

## The uploader (#66).

antilia-uploader-list = Importations
antilia-uploader-ready = Prêt à envoyer
antilia-uploader-queued = Attend son tour
antilia-uploader-starting = Démarrage…
antilia-uploader-sent = { $sent } sur { $size }
antilia-uploader-rate = { $rate }/s
antilia-uploader-remaining = encore { $time }
antilia-uploader-paused = En pause à { $sent } sur { $size }
antilia-uploader-retrying = La connexion a été interrompue, nouvel essai dans { $time }
antilia-uploader-offline = Hors ligne : reprend dès que le réseau revient
antilia-uploader-interrupted = Arrêté à { $sent } sur { $size } : choisissez de nouveau le fichier pour continuer
antilia-uploader-disconnected = Connexion perdue à { $sent } sur { $size } : en attente
antilia-uploader-done = { $size } importés
antilia-uploader-failed = L’importation a échoué
antilia-uploader-lost = La connexion au serveur a été interrompue
antilia-uploader-server-error = Le serveur a refusé l’importation ({ $status })
antilia-uploader-canceled = Annulé
antilia-uploader-too-large = Plus de { $size }, le maximum pour un fichier
antilia-uploader-start = Démarrer { $file }
antilia-uploader-pause = Mettre { $file } en pause
antilia-uploader-resume = Reprendre { $file }
antilia-uploader-cancel = Annuler { $file }
antilia-uploader-remove = Retirer { $file } de la liste
antilia-uploader-pause-all = Tout mettre en pause
antilia-uploader-resume-all = Tout reprendre
antilia-uploader-clear-finished = Retirer les terminés
antilia-uploader-reconnected = La connexion est revenue. Reprendre les importations ?
antilia-uploader-recalled = Des importations commencées plus tôt ne sont pas terminées. Les continuer ? Choisissez de nouveau leurs fichiers.
antilia-uploader-resume-uploads = Reprendre
antilia-uploader-cancel-uploads = Annuler
antilia-uploader-continue-uploads = Continuer
antilia-uploader-discard-uploads = Abandonner
antilia-uploader-continue-file = Continuer { $file } : le choisir de nouveau
antilia-picker-choose = Choisir un fichier…
antilia-picker-choose-many = Choisir des fichiers…
antilia-picker-drop = Déposez un fichier ici ou
antilia-picker-drop-many = Déposez des fichiers ici ou
antilia-picker-browse = parcourez
antilia-picker-none = Aucun fichier choisi
antilia-picker-chosen = { $count } fichiers, { $size }
antilia-picker-clear = Effacer
antilia-picker-rejected = Non accepté : { $file }
antilia-picker-too-large = { $file } : plus de { $most }, le maximum pour un fichier
antilia-picker-too-many = { $count } fichiers, plus que les { $most } envoyés en une fois
antilia-picker-too-much = { $size } au total, plus que les { $most } envoyés en une fois
antilia-picker-remove = Retirer { $file }
antilia-upload-too-large = Plus de { $size }, le maximum pour un fichier.
antilia-upload-too-many =
    { $count ->
        [one] Un fichier au plus : retirez-le d’abord.
       *[other] { $count } fichiers au plus : retirez-en un d’abord.
    }
antilia-upload-too-many-at-once = { $count } importations à la fois au plus : terminez-en ou annulez-en une d’abord.
antilia-upload-wrong-type = Le fichier n’est pas d’un type que ce champ accepte.
antilia-upload-grant = Cette page est trop ancienne pour poursuivre l’importation : rechargez-la.
antilia-upload-no-room = Le serveur n’a pas de place pour le fichier en ce moment : réessayez plus tard.
antilia-upload-lost = Le serveur n’a plus l’importation : choisissez à nouveau le fichier.
antilia-upload-missing = Une importation n’est pas terminée ou n’est plus là : choisissez de nouveau son fichier.

## The tabs (#65).

# The button that opens the menu of all tabs, when they do not fit: TabsOverflowMenuBehavior.
antilia-tabs-all = Tous les onglets

## The menu (#113).

# The accessible name of the menu bar, which a page names its own way for one menu.
antilia-menu-label = Menu

## The wizard (#65).

# Its buttons: the step before, the step after, and the end, on the last step.
antilia-wizard-previous = Précédent
antilia-wizard-next = Suivant
antilia-wizard-finish = Terminer

## The CRUD panel (#155).

# The search of the toolbar, its field's label for screen readers and its button, and the button of a new record.
antilia-crud-search-label = Rechercher
antilia-crud-search = Rechercher
antilia-crud-new = Nouveau
# The column of the rows' actions, and the actions.
antilia-crud-actions = Actions
antilia-crud-edit = Modifier
antilia-crud-delete = Supprimer
# The dialog that creates or edits a record, and its buttons.
antilia-crud-new-title = Nouvel enregistrement
antilia-crud-edit-title = Modifier l’enregistrement
antilia-crud-save = Enregistrer
antilia-crud-cancel = Annuler
# The dialog that asks before deleting a record; `-record` when the application names it.
antilia-crud-delete-title = Supprimer l’enregistrement
antilia-crud-delete-question = Supprimer cet enregistrement ?
antilia-crud-delete-question-record = Supprimer « { $record } » ?
# What the panel did.
antilia-crud-added = L’enregistrement a été ajouté.
antilia-crud-added-record = « { $record } » a été ajouté.
antilia-crud-saved = L’enregistrement a été enregistré.
antilia-crud-saved-record = « { $record } » a été enregistré.
antilia-crud-deleted = L’enregistrement a été supprimé.
antilia-crud-deleted-record = « { $record } » a été supprimé.
# A record changed by someone else since it was read is neither saved nor deleted.
antilia-crud-changed = Quelqu’un d’autre a modifié cet enregistrement depuis que vous l’avez ouvert ; il n’a pas été enregistré. Fermez-le et rouvrez-le pour voir ses modifications.
antilia-crud-delete-changed = Quelqu’un d’autre a modifié cet enregistrement depuis que vous avez demandé sa suppression ; il n’a pas été supprimé.
# A row that is no longer in the list: deleted since, or a key the list did not show.
antilia-crud-gone = Cet enregistrement n’est plus dans la liste. La liste a été rechargée.

## The themes (#223), Advanced Widgets' ThemeChoice.

# The label of the choice, and the label of each theme: the browser's light or dark one, then Advanced Widgets'.
antilia-theme-choice = Thème
antilia-theme-browser = Automatique (clair ou sombre)
antilia-theme-default = Par défaut (orange)
antilia-theme-blue = Bleu
antilia-theme-red = Rouge
antilia-theme-grey = Gris
antilia-theme-green = Vert
antilia-theme-navy = Bleu marine
antilia-theme-light-blue = Bleu clair
antilia-theme-magenta = Magenta
antilia-theme-rose = Rose
antilia-theme-dark = Sombre
antilia-theme-bootstrap = Bootstrap
antilia-theme-bootstrap-dark = Bootstrap (sombre)

## The looks (#223), Advanced Widgets' LookChoice.

# The label of the choice, and the label of each look: the widgets' own, then those of a framework of CSS.
antilia-look-choice = Apparence
antilia-look-antilia = Antilia
antilia-look-bootstrap = Bootstrap
antilia-look-daisyui = daisyUI
