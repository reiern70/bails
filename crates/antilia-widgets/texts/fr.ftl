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
antilia-table-rows-error = Les lignes n’ont pas pu être chargées.
# The buttons of the pages: Wicket's PagingNavigator.
antilia-table-first = Première page
antilia-table-previous = Page précédente
antilia-table-next = Page suivante
antilia-table-last = Dernière page
antilia-table-confirm = Confirmer
antilia-table-cancel = Annuler
antilia-table-select-row = Sélectionner la ligne
antilia-table-select-page = Sélectionner toutes les lignes de cette page
antilia-table-more = Afficher plus
antilia-table-page = Aller à la page { $page }
antilia-table-rows-per-page = Lignes par page
antilia-table-selected-count = Sélection : { $count }
antilia-table-clear-selection = Effacer la sélection
antilia-table-page-selected = Les { $count } lignes de cette page sont sélectionnées.
antilia-table-select-all = Sélectionner les { $total } lignes
antilia-table-all-selected = Les { $total } lignes sont sélectionnées.
antilia-table-columns = Colonnes
antilia-table-apply = Appliquer
antilia-table-export-csv = Exporter en CSV
antilia-table-export-xlsx = Exporter vers Excel
antilia-table-export-most = { $label } (seulement les { $count } premières lignes)
antilia-table-move-column = Déplacer la colonne : faites-la glisser ou utilisez les touches fléchées
antilia-table-resize-column = Redimensionner la colonne

## The drop-down (#64).

antilia-dropdown-placeholder = Choisir…
antilia-dropdown-filter = Filtrer…
antilia-dropdown-no-match = Aucun résultat
antilia-dropdown-more = +{ $count } autres
antilia-dropdown-remove = Retirer { $choice }


## The palette (#403).

antilia-palette-available-title = Disponibles
antilia-palette-selected-title = Sélectionnés
antilia-palette-add = Ajouter
antilia-palette-add-all = Tout ajouter
antilia-palette-remove = Retirer
antilia-palette-remove-all = Tout retirer
antilia-palette-up = Monter
antilia-palette-down = Descendre
antilia-palette-filter = Filtrer…
antilia-palette-empty = Aucun élément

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
antilia-datepicker-months = janvier, février, mars, avril, mai, juin, juillet, août, septembre, octobre, novembre, décembre
antilia-datepicker-months-short = janv., févr., mars, avr., mai, juin, juil., août, sept., oct., nov., déc.
antilia-datepicker-weekdays = dimanche, lundi, mardi, mercredi, jeudi, vendredi, samedi
antilia-datepicker-weekdays-short = dim., lun., mar., mer., jeu., ven., sam.
antilia-datepicker-am = AM
antilia-datepicker-pm = PM
antilia-datepicker-pattern = dd/MM/yyyy
antilia-datepicker-pattern-time = dd/MM/yyyy HH:mm
antilia-datepicker-pattern-time-12 = dd/MM/yyyy hh:mm a
antilia-datepicker-day-label = { $weekday } { $day } { $month } { $year }
antilia-datepicker-month-title = { $month } { $year }
antilia-datepicker-years-title = { $first } – { $last }
antilia-datepicker-too-early = { $label } doit être le { $min } ou après.
antilia-datepicker-too-late = { $label } doit être le { $max } ou avant.
antilia-timefield-too-early = { $label } doit être { $min } ou après.
antilia-timefield-too-late = { $label } doit être { $max } ou avant.
antilia-datepicker-twice = { $label } : { $time } a lieu deux fois dans le fuseau { $zone } au changement d’heure ; choisissez laquelle des deux, ou une autre heure.
antilia-datepicker-never = { $label } : { $time } n’existe pas dans le fuseau { $zone } au changement d’heure ; choisissez une autre heure.

## The auto-complete and the chips (#64).

antilia-autocomplete-placeholder = Tapez pour rechercher…
antilia-autocomplete-no-match = Aucun résultat
antilia-autocomplete-searching = Recherche…
antilia-autocomplete-remove = Retirer { $choice }
antilia-autocomplete-too-many = { $max } valeurs au plus.

## The dialog (#63).

# The title of the button closing a dialog, unless its template gives one: Advanced Widgets' Modal.close.
antilia-dialog-close = Fermer
antilia-dialog-discard-title = Abandonner les modifications ?
antilia-dialog-discard-message = Les modifications ne sont pas enregistrées.
antilia-dialog-keep = Continuer
antilia-dialog-discard = Abandonner
antilia-floating-panel-close = Fermer
antilia-popover-close = Fermer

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
antilia-uploader-queued = Attend son tour
antilia-uploader-ready = Prêt à envoyer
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
antilia-uploader-processing = { $size } envoyés, le serveur reçoit les fichiers…
antilia-uploader-blocked = Attendez la fin de l’importation : la requête a été arrêtée
antilia-uploader-canceled = Annulé
antilia-uploader-too-large = Plus de { $size }, le maximum pour un fichier
antilia-uploader-pause = Mettre { $file } en pause
antilia-uploader-resume = Reprendre { $file }
antilia-uploader-start = Démarrer { $file }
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
antilia-picker-clear = Effacer
antilia-picker-rejected = Non accepté : { $file }
antilia-picker-chosen = { $count } fichiers, { $size }
antilia-picker-too-large = { $file } : plus de { $size }, le maximum pour un fichier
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
antilia-upload-none = Aucun fichier choisi.
antilia-upload-too-much = Les fichiers pèsent plus de { $total } ensemble, le maximum envoyé en une fois.
antilia-upload-grant = Cette page est trop ancienne pour poursuivre l’importation : rechargez-la.
antilia-upload-no-room = Le serveur n’a pas de place pour le fichier en ce moment : réessayez plus tard.
antilia-upload-lost = Le serveur n’a plus l’importation : choisissez à nouveau le fichier.
antilia-upload-missing = Une importation n’est pas terminée ou n’est plus là : choisissez de nouveau son fichier.

## The tabs (#65).

# The button that opens the menu of all tabs, when they do not fit: TabsOverflowMenuBehavior.
antilia-tabs-all = Tous les onglets
antilia-tabs-close = Fermer
antilia-tabs-close-tab = Fermer { $tab }
antilia-tabs-modified = Modifications non enregistrées
antilia-tabs-close-modified-title = Fermer { $tab } ?
antilia-tabs-close-modified = Les modifications de { $tab } ne sont pas enregistrées. Fermer l’onglet et les perdre ?
antilia-tabs-discard = Fermer et les perdre
antilia-tabs-keep = Le garder ouvert

antilia-tree-expand = Déplier
antilia-tree-collapse = Replier
antilia-tree-empty = Rien à afficher
antilia-tree-loading = Chargement…

antilia-infinite-list-loading = Chargement…
antilia-infinite-list-end = Les { $count } éléments sont affichés
antilia-infinite-list-most = Les { $shown } premiers éléments sur { $count } sont affichés
antilia-infinite-list-empty = Rien à afficher
antilia-infinite-list-more = Afficher plus
antilia-infinite-list-earlier = Afficher les précédents

## The breadcrumb (#117): its name, and the button showing the crumbs hidden.

antilia-breadcrumb-label = Fil d'Ariane
antilia-breadcrumb-more = Afficher tout le chemin ({ $count } de plus)
## The split panel (#115): its divider and the buttons on it.

antilia-split-divider = Faites glisser, ou utilisez les touches fléchées, pour redimensionner les volets
antilia-split-collapse-left = Masquer le volet de gauche
antilia-split-collapse-right = Masquer le volet de droite
antilia-split-collapse-top = Masquer le volet du haut
antilia-split-collapse-bottom = Masquer le volet du bas
antilia-split-restore = Afficher les deux volets

## The resizable elements (#417): the handle.

antilia-resizable-handle = Faites glisser, ou utilisez les touches fléchées, pour redimensionner

## The throttle (#419): a session's slowdown, and the button that opens it.

antilia-throttle-delay = Délai Ajax
antilia-throttle-upload = Vitesse d’importation
antilia-throttle-hint = Pour cette session seulement, le serveur attend avant chaque requête Ajax et lit les fichiers envoyés à la vitesse choisie : la page comme sur un réseau lent.
antilia-throttle-timerless = Le serveur n’a pas de minuterie : rien n’est ralenti.
antilia-throttle-delay-none = Aucun
antilia-throttle-delay-half-second = 0,5 s
antilia-throttle-delay-second = 1 s
antilia-throttle-delay-two-seconds = 2 s
antilia-throttle-delay-five-seconds = 5 s
antilia-throttle-upload-full = Pleine vitesse
antilia-throttle-upload-megabyte = 1 Mo/s
antilia-throttle-upload-quarter-megabyte = 256 ko/s
antilia-throttle-upload-slow = 64 ko/s
antilia-throttle-button = Ralentir Ajax et les importations
antilia-throttle-title = Ralentir
antilia-throttle-state-delay = Ajax +{ $delay }
antilia-throttle-state-upload = Importations { $speed }

## The menu (#113).

# The accessible name of the menu bar, which a page names its own way for one menu.
antilia-menu-label = Menu

## The wizard (#65).

# Its buttons: the step before, the step after, and the end, on the last step.
antilia-wizard-previous = Précédent
antilia-wizard-next = Suivant
antilia-wizard-finish = Terminer
antilia-wizard-cancel = Annuler
antilia-wizard-first = Première étape
antilia-wizard-last = Dernière étape
antilia-wizard-steps = Étapes

## The CRUD panel (#155).

# The search of the toolbar, its field's label for screen readers and its button, and the button of a new record.
antilia-crud-search-label = Rechercher
antilia-crud-search = Rechercher
antilia-crud-filters = { $count ->
    [0] Filtres
   *[other] Filtres ({ $count })
}
antilia-crud-filter = Filtrer
antilia-crud-filter-clear = Effacer
antilia-crud-filter-from = De
antilia-crud-filter-to = À
antilia-crud-filter-any = Indifférent
antilia-crud-filter-yes = Oui
antilia-crud-filter-no = Non
antilia-crud-saved-view-name = Nom de la vue
antilia-crud-saved-view-shared = Partagée avec les autres
antilia-crud-saved-view-save = Enregistrer la vue
antilia-crud-saved-view-saved = La vue « { $view } » a été enregistrée.
antilia-crud-saved-view-not-saved = La vue n’a pas été enregistrée : connectez-vous, donnez-lui un nom ou supprimez d’abord une de vos vues.
antilia-crud-saved-view-deleted = La vue « { $view } » a été supprimée.
antilia-crud-saved-view-gone = Cette vue n’existe plus.
antilia-crud-saved-view-shared-mark = partagée
antilia-crud-saved-view-delete = Supprimer
antilia-crud-facets = Affiner
antilia-crud-facets-apply = Appliquer
antilia-crud-facets-more = Plus
antilia-crud-facets-less = Moins
antilia-crud-facets-clear = Tout effacer
antilia-crud-facets-remove = Retirer
antilia-crud-facets-search = Rechercher parmi les valeurs
antilia-crud-facets-pick = Choisir…
antilia-crud-pick-confirm = Choisir
antilia-crud-new = Nouveau
# The column of the rows' actions, and the actions.
antilia-crud-actions = Actions
antilia-crud-edit = Modifier
antilia-crud-delete = Supprimer
# The dialog that creates or edits a record, and its buttons.
antilia-crud-new-title = Nouvel enregistrement
antilia-crud-edit-title = Modifier l’enregistrement
antilia-crud-edit-title-record = Modifier { $record }
antilia-crud-save = Enregistrer
antilia-crud-cancel = Annuler
# The dialog that asks before deleting a record; `-record` when the application names it.
antilia-crud-delete-title = Supprimer l’enregistrement
antilia-crud-delete-question = Supprimer cet enregistrement ? Cette action est irréversible.
antilia-crud-delete-question-record = Supprimer « { $record } » ? Cette action est irréversible.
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
antilia-crud-taken = Un autre enregistrement a déjà cette clé ; il n’a pas été ajouté.
antilia-crud-refused = La base de données a refusé cet enregistrement ; il n’a pas été enregistré. Vérifiez ses valeurs et réessayez.
# What the database refused, by the kind of constraint: at the fields it is about, or above the form.
antilia-crud-refused-unique = Un autre enregistrement a déjà une valeur qui doit être unique ; cet enregistrement n’a pas été enregistré.
antilia-crud-refused-reference = L’enregistrement auquel celui-ci fait référence n’existe pas ; il n’a pas été enregistré. Choisissez-en un autre.
antilia-crud-refused-check = La base de données n’accepte pas cette valeur ; l’enregistrement n’a pas été enregistré. Vérifiez-la et réessayez.
antilia-crud-refused-required = Il manque une valeur dont la base de données a besoin ; l’enregistrement n’a pas été enregistré.
antilia-crud-delete-refused = La base de données a refusé de supprimer cet enregistrement ; il n’a pas été supprimé. D’autres enregistrements y font peut-être encore référence.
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

## The theme editor (#231), Advanced Widgets' ThemeEditorPanel.

antilia-theme-editor-start = Partir de
antilia-theme-editor-again = Recommencer
antilia-theme-editor-scheme = Couleurs
antilia-theme-editor-light = Claires
antilia-theme-editor-dark = Sombres
antilia-theme-editor-name = Nom
antilia-theme-editor-class = Nom de la classe
antilia-theme-editor-apply = Appliquer
antilia-theme-editor-pick = Choisir la couleur de { $property }
antilia-theme-editor-css = La feuille de style de votre thème
antilia-theme-editor-rust = Votre thème en Rust
antilia-theme-editor-download-css = Télécharger le CSS
antilia-theme-editor-download-rust = Télécharger le Rust
antilia-theme-editor-copy-css = Copier le CSS
antilia-theme-editor-copy-rust = Copier le Rust
antilia-theme-editor-yours = Votre thème :
antilia-theme-editor-copy = Copier dans le presse-papiers
antilia-theme-editor-contrast = { $foreground } sur { $background } a un contraste de { $ratio }:1, moins que les { $needed }:1 que demande WCAG.
antilia-theme-editor-contrast-fine = Chaque texte a le contraste que demande WCAG.
antilia-theme-editor-empty = Écrivez une valeur.
antilia-theme-editor-too-long = La valeur est trop longue.
antilia-theme-editor-not-a-color = Ce n’est pas une couleur : écrivez #rrggbb, rgb(…), hsl(…) ou transparent.
antilia-theme-editor-out-of-range = Un nombre est hors de sa plage.
antilia-theme-editor-not-a-shadow = Ce n’est pas une ombre : écrivez des longueurs et une couleur, comme 0 1px 3px rgba(0, 0, 0, 0.2), ou none.
antilia-theme-editor-refused = N’utilisez que des minuscules, des chiffres et des tirets.
antilia-theme-editor-taken = Un thème d’Advanced Widgets l’a déjà.
antilia-theme-editor-property-primary = les en-têtes, la barre d’une barre de progression
antilia-theme-editor-property-primary-dark = les bordures et les dégradés à côté de la couleur principale
antilia-theme-editor-property-on-primary = le texte sur la couleur principale
antilia-theme-editor-property-accent = les liens, le focus et les indicateurs de glissement
antilia-theme-editor-property-text = le texte
antilia-theme-editor-property-surface = le fond du contenu, comme les lignes
antilia-theme-editor-property-surface-alt = le fond alterné, comme une ligne sur deux
antilia-theme-editor-property-hover = le fond du contenu sous le pointeur
antilia-theme-editor-property-selected = le fond du contenu sélectionné
antilia-theme-editor-property-highlight = le fond des avis
antilia-theme-editor-property-toolbar = le fond des barres d’outils
antilia-theme-editor-property-border = les bordures
antilia-theme-editor-property-progress = la partie remplie d’une barre de progression
antilia-theme-editor-property-progress-dark = la fin du dégradé de la partie remplie
antilia-theme-editor-property-track = la partie vide d’une barre de progression
antilia-theme-editor-property-veil = l’assombrissement du contenu bloqué par un voile ou une boîte de dialogue
antilia-theme-editor-property-color-scheme = le jeu de couleurs des contrôles de formulaire
antilia-theme-editor-property-success = la couleur de ce qui a réussi, comme une notification de succès
antilia-theme-editor-property-error = la couleur de ce qui a échoué, comme une notification d’erreur
antilia-theme-editor-property-warning = la couleur de ce qui demande de l’attention, comme un avertissement
antilia-theme-editor-property-info = la couleur de l’information, comme une notification d’information
antilia-theme-editor-property-page = le fond de la page, autour du contenu
antilia-theme-editor-property-nav = le fond de la navigation, comme une barre latérale
antilia-theme-editor-property-primary-soft = une teinte douce de la couleur primaire, derrière l’élément courant d’un menu
antilia-theme-editor-property-primary-text = la couleur primaire en texte, comme l’élément courant d’un menu ou le texte d’une puce
antilia-theme-editor-property-muted = le texte secondaire, comme les aides et les libellés
antilia-theme-editor-property-accent-hover = les liens sous le pointeur
antilia-theme-editor-property-shadow = l’ombre du contenu en relief, comme les cartes
antilia-theme-editor-property-focus = l’anneau autour d’un contrôle qui a le focus

## The desktop (#418): its taskbar, its windows' buttons, its menus and its dialogs.

antilia-desktop-taskbar = Fenêtres
antilia-desktop-move = Déplacer la barre des tâches : faites-la glisser ou appuyez sur une touche fléchée
antilia-desktop-menu = Toutes les fenêtres
antilia-desktop-new-window = Ouvrir une fenêtre
antilia-desktop-panes = Bureaux
antilia-desktop-default-pane = Principal
antilia-desktop-new-pane = Nouveau bureau
antilia-desktop-new-pane-name = Bureau { $number }
antilia-desktop-rename-pane = Renommer le bureau
antilia-desktop-rename-pane-title = Renommer { $pane }
antilia-desktop-remove-pane = Supprimer le bureau
antilia-desktop-pane-name = Nom
antilia-desktop-move-to-pane = Déplacer vers un autre bureau
antilia-desktop-move-to-new-pane = Nouveau bureau…
antilia-desktop-minimize = Réduire
antilia-desktop-maximize = Agrandir
antilia-desktop-restore = Restaurer
antilia-desktop-close = Fermer
antilia-desktop-grid = Disposer les fenêtres en mosaïque
antilia-desktop-columns = Fenêtres côte à côte
antilia-desktop-rows = Fenêtres les unes au-dessus des autres
antilia-desktop-cascade = Disposer les fenêtres en cascade
antilia-desktop-expand = Remplir la page
antilia-desktop-collapse = Revenir dans la page
antilia-desktop-open-windows = Ouvertes
antilia-desktop-closed-windows = Fermées
antilia-desktop-close-modified-title = Fermer { $window } ?
antilia-desktop-close-modified = Les modifications de { $window } ne sont pas enregistrées. Fermer la fenêtre et les perdre ?
antilia-desktop-discard = Fermer et les perdre
antilia-desktop-keep = La garder ouverte
antilia-desktop-ok = OK
antilia-desktop-cancel = Annuler

## The code editor (#421): its handle, and CodeMirror's phrases.

antilia-code-editor-resize = Faites glisser, ou utilisez les flèches, pour redimensionner l'éditeur
antilia-code-editor-find = Rechercher
antilia-code-editor-replace = Remplacer
antilia-code-editor-next = suivant
antilia-code-editor-previous = précédent
antilia-code-editor-all = tout
antilia-code-editor-match-case = respecter la casse
antilia-code-editor-regexp = expression régulière
antilia-code-editor-by-word = mot entier
antilia-code-editor-replace-one = remplacer
antilia-code-editor-replace-all = tout remplacer
antilia-code-editor-close = fermer
antilia-code-editor-current-match = occurrence actuelle
antilia-code-editor-on-line = à la ligne
antilia-code-editor-replaced-matches = $ occurrences remplacées
antilia-code-editor-replaced-match = occurrence remplacée à la ligne $
antilia-code-editor-go-to-line = Aller à la ligne
antilia-code-editor-go = aller
antilia-code-editor-control-character = Caractère de contrôle
antilia-code-editor-selection-deleted = Sélection supprimée
antilia-code-editor-folded-code = code replié
antilia-code-editor-unfold = déplier
antilia-code-editor-fold-line = Replier la ligne
antilia-code-editor-unfold-line = Déplier la ligne
antilia-code-editor-folded-lines = Lignes repliées
antilia-code-editor-unfolded-lines = Lignes dépliées
antilia-code-editor-to = à
antilia-code-editor-diagnostics = Diagnostics
antilia-code-editor-no-diagnostics = Aucun diagnostic
antilia-code-editor-errors = Erreurs dans le texte
antilia-json-end = Ligne { $line }, colonne { $column } : le JSON se termine trop tôt.
antilia-json-value = Ligne { $line }, colonne { $column } : une valeur était attendue, pas { $found }.
antilia-json-name = Ligne { $line }, colonne { $column } : un nom entre guillemets doubles était attendu, pas { $found }.
antilia-json-colon = Ligne { $line }, colonne { $column } : ':' était attendu, pas { $found }.
antilia-json-object-next = Ligne { $line }, colonne { $column } : ',' ou '{"}"}' était attendu, pas { $found }.
antilia-json-array-next = Ligne { $line }, colonne { $column } : ',' ou ']' était attendu, pas { $found }.
antilia-json-trailing = Ligne { $line }, colonne { $column } : rien ne devrait suivre la valeur, mais { $found } la suit.
antilia-json-string = Ligne { $line }, colonne { $column } : { $found } n’est pas permis ici dans une chaîne.
antilia-json-number = Ligne { $line }, colonne { $column } : le nombre n’est pas valide à { $found }.
antilia-markdown-preview-label = Aperçu
antilia-markdown-preview-placeholder = Rien à prévisualiser

## The rich text editor (#422): its toolbars, their menus and forms, its count and its errors.

antilia-rich-text-editor-tool-heading = Style de texte
antilia-rich-text-editor-tool-bold = Gras
antilia-rich-text-editor-tool-italic = Italique
antilia-rich-text-editor-tool-underline = Souligné
antilia-rich-text-editor-tool-strike = Barré
antilia-rich-text-editor-tool-code = Code
antilia-rich-text-editor-tool-superscript = Exposant
antilia-rich-text-editor-tool-subscript = Indice
antilia-rich-text-editor-tool-text-color = Couleur du texte
antilia-rich-text-editor-tool-text-background = Couleur de fond
antilia-rich-text-editor-tool-link = Lien
antilia-rich-text-editor-tool-bullet-list = Liste à puces
antilia-rich-text-editor-tool-ordered-list = Liste numérotée
antilia-rich-text-editor-tool-task-list = Liste de tâches
antilia-rich-text-editor-tool-blockquote = Citation
antilia-rich-text-editor-tool-code-block = Bloc de code
antilia-rich-text-editor-tool-horizontal-rule = Ligne horizontale
antilia-rich-text-editor-tool-table = Tableau
antilia-rich-text-editor-tool-image = Image
antilia-rich-text-editor-tool-align-left = Aligner à gauche
antilia-rich-text-editor-tool-align-center = Centrer
antilia-rich-text-editor-tool-align-right = Aligner à droite
antilia-rich-text-editor-tool-align-justify = Justifier
antilia-rich-text-editor-tool-clear-formatting = Effacer la mise en forme
antilia-rich-text-editor-tool-undo = Annuler
antilia-rich-text-editor-tool-redo = Rétablir
antilia-rich-text-editor-paragraph = Paragraphe
antilia-rich-text-editor-plain-code = Texte brut
antilia-rich-text-editor-heading = Titre { $level }
antilia-rich-text-editor-default-color = Par défaut
antilia-rich-text-editor-no-background = Aucune
antilia-rich-text-editor-recent-colors = Récentes
antilia-rich-text-editor-color-gray = Gris
antilia-rich-text-editor-color-brown = Brun
antilia-rich-text-editor-color-red = Rouge
antilia-rich-text-editor-color-orange = Orange
antilia-rich-text-editor-color-yellow = Jaune
antilia-rich-text-editor-color-lime = Citron vert
antilia-rich-text-editor-color-green = Vert
antilia-rich-text-editor-color-teal = Sarcelle
antilia-rich-text-editor-color-cyan = Cyan
antilia-rich-text-editor-color-blue = Bleu
antilia-rich-text-editor-color-indigo = Indigo
antilia-rich-text-editor-color-purple = Violet
antilia-rich-text-editor-color-pink = Rose
antilia-rich-text-editor-table-insert = Insérer un tableau
antilia-rich-text-editor-table-row-before = Insérer une ligne au-dessus
antilia-rich-text-editor-table-row-after = Insérer une ligne en dessous
antilia-rich-text-editor-table-row-delete = Supprimer la ligne
antilia-rich-text-editor-table-column-before = Insérer une colonne avant
antilia-rich-text-editor-table-column-after = Insérer une colonne après
antilia-rich-text-editor-table-column-delete = Supprimer la colonne
antilia-rich-text-editor-table-header-row = Ligne d'en-tête
antilia-rich-text-editor-table-delete = Supprimer le tableau
antilia-rich-text-editor-link-address = Adresse
antilia-rich-text-editor-link-new-tab = Ouvrir dans un nouvel onglet
antilia-rich-text-editor-link-invalid = Les liens mènent seulement à des adresses web ou de courriel.
antilia-rich-text-editor-link-remove = Supprimer le lien
antilia-rich-text-editor-image-address = Adresse de l'image
antilia-rich-text-editor-image-text = Texte pour les lecteurs d'écran
antilia-rich-text-editor-image-invalid = Cette adresse d'image n'est pas permise.
antilia-rich-text-editor-image-remove = Supprimer l'image
antilia-rich-text-editor-apply = Appliquer
antilia-rich-text-editor-cancel = Annuler
antilia-rich-text-editor-toolbar = Mise en forme
antilia-rich-text-editor-bubble = Mise en forme de la sélection
antilia-rich-text-editor-characters = { $count } caractères
antilia-rich-text-editor-character = { $count } caractère
antilia-rich-text-editor-characters-of-limit = { $count } caractères sur { $limit }
antilia-rich-text-editor-words = { $count } mots
antilia-rich-text-editor-word = { $count } mot
antilia-rich-text-editor-task = Tâche : { $task }
antilia-rich-text-editor-paste-lost = Une partie du collage a été écartée : { $lost }.
antilia-rich-text-editor-paste-scripts = scripts
antilia-rich-text-editor-paste-embedded = contenu intégré
antilia-rich-text-editor-paste-forms = champs de formulaire
antilia-rich-text-editor-paste-images = images
antilia-rich-text-editor-paste-tables = tableaux
antilia-rich-text-editor-paste-links = liens
antilia-rich-text-editor-paste-formatting = mise en forme
antilia-rich-text-editor-resize = Faites glisser, ou utilisez les flèches, pour redimensionner l'éditeur
antilia-rich-text-editor-rejected = Le texte contient ce que l'éditeur n'accepte pas : { $names }

# The uploads of the rich text editor (#422).
antilia-rich-text-editor-tool-images = Images du texte
antilia-rich-text-editor-tool-stored-image = Insérer une image enregistrée
antilia-rich-text-editor-tool-attachment = Joindre un fichier
antilia-rich-text-editor-tool-attachments = Fichiers du texte
antilia-rich-text-editor-upload-images = Téléverser des images…
antilia-rich-text-editor-upload-images-title = Téléverser des images
antilia-rich-text-editor-drop-images = Déposez les images ici
antilia-rich-text-editor-choose-images = Choisir des images…
antilia-rich-text-editor-attach-files = Joindre des fichiers…
antilia-rich-text-editor-attach-files-title = Joindre des fichiers
antilia-rich-text-editor-drop-files = Déposez les fichiers ici
antilia-rich-text-editor-choose-files = Choisir des fichiers…
antilia-rich-text-editor-insert = Insérer
antilia-rich-text-editor-close = Fermer
antilia-rich-text-editor-upload = Téléverser
antilia-rich-text-editor-scale-title = Images trop grandes
antilia-rich-text-editor-scale-text = Ces images dépassent { $most } pixels. Cochez celles à réduire ; les autres sont écartées.
antilia-rich-text-editor-find-images = Nom de l’image
antilia-rich-text-editor-uploading = Téléversement de { $name }…
antilia-rich-text-editor-attaching = Ajout de { $name }…
antilia-rich-text-editor-cancel-upload = Annuler le téléversement de { $name }
antilia-rich-text-editor-upload-done = Téléversé
antilia-rich-text-editor-upload-failed = { $name } n’a pas pu être téléversé.
antilia-rich-text-editor-upload-too-large = { $name } dépasse { $size }.
antilia-rich-text-editor-upload-type = { $name } n’est pas une image d’un type que l’éditeur accepte : { $types }.
antilia-rich-text-editor-upload-unscanned = { $name } n’a pas pu être vérifié, l’éditeur ne l’accepte donc pas.
antilia-rich-text-editor-upload-too-many = { $count } images au plus à la fois : { $left } écartées.
antilia-rich-text-editor-upload-too-big = { $name } mesure { $size } pixels, plus que { $most }.
antilia-rich-text-editor-attachment-type = { $name } n’est pas un fichier d’un type que l’éditeur accepte : { $types }.
antilia-rich-text-editor-attach-too-many = { $count } fichiers au plus à la fois : { $left } écartés.
antilia-rich-text-editor-remove-file = Retirer { $name }
antilia-rich-text-editor-delete-file = Supprimer { $name }
antilia-rich-text-editor-no-images = Le texte n’a pas d’images.
antilia-rich-text-editor-no-attachments = Le texte n’a pas de fichiers.
antilia-rich-text-editor-the-image = L’image
antilia-rich-text-editor-the-file = Le fichier
antilia-rich-text-editor-finding-images = Recherche…
antilia-rich-text-editor-no-stored-images = Aucune image enregistrée trouvée.
antilia-rich-text-editor-scale-down = Réduire { $name } à { $size }
antilia-rich-text-editor-store-permanently = Enregistrer durablement
antilia-rich-text-editor-issue-spelling = Orthographe
antilia-rich-text-editor-issue-grammar = Grammaire
antilia-rich-text-editor-issue-style = Style
antilia-rich-text-editor-issue-replacements = Remplacements
antilia-rich-text-editor-issue-replace = Remplacer par { $text }
antilia-rich-text-editor-issue-delete = Supprimer
antilia-rich-text-editor-issue-none = Aucune suggestion
antilia-rich-text-editor-issue-ignore = Ignorer
antilia-rich-text-editor-issue-close = Fermer
antilia-rich-text-editor-suggestions = Suggestions
antilia-rich-text-editor-suggestions-none = Rien trouvé
antilia-rich-text-editor-suggestions-finding = Recherche…
antilia-rich-text-editor-proofread-failed = Le texte n’a pas pu être vérifié.
antilia-rich-text-editor-suggest-failed = Rien n’a pu être trouvé.
antilia-rich-text-editor-permanent-failed = { $name } n’a pas pu être enregistré durablement.
antilia-chart-empty = Aucun enregistrement à dessiner.
antilia-chart-others = Autres
antilia-qr-code = Code QR
antilia-event-calendar-previous = Précédent
antilia-event-calendar-next = Suivant
antilia-event-calendar-today = Aujourd’hui
antilia-event-calendar-month = Mois
antilia-event-calendar-week = Semaine
antilia-event-calendar-day = Jour
antilia-event-calendar-all-day = Toute la journée
antilia-event-calendar-more = { $count } de plus
antilia-crud-view-table = Tableau
antilia-crud-view-chart = Graphique
antilia-crud-chart-by = Grouper par
antilia-crud-chart-by-month = { $column } par mois
antilia-crud-chart-by-year = { $column } par année
antilia-crud-chart-measure = Afficher
antilia-crud-chart-count = Nombre
antilia-crud-chart-sum = Somme de { $column }
antilia-crud-chart-average = Moyenne de { $column }
antilia-crud-chart-show = Dessiner
antilia-crud-chart-more = Les { $groups } groupes les plus grands ; les autres sont omis.
antilia-crud-view-groups = Groupes
antilia-crud-groups-show = Afficher
antilia-crud-groups-rows =
    { $count ->
        [one] Une ligne
       *[other] { $count } lignes
    }
antilia-crud-groups-empty = Aucun enregistrement à grouper.
antilia-question-confirm = Confirmer
antilia-question-cancel = Annuler
