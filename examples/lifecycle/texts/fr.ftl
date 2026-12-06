# The application's texts in French: what the page says of what the listeners heard, of the sessions
# and of the requests.

sessions-live = { $count ->
    [0] Aucune session n’est gardée pour l’instant.
    [one] Une session est gardée pour l’instant.
   *[other] { $count } sessions sont gardées pour l’instant.
}
signed-in = Vous êtes connecté en tant que { $user }.
signed-out = Vous n’êtes pas connecté.
answered = { $count ->
    [0] Aucune requête n’a encore reçu de réponse.
    [one] Une requête a reçu une réponse depuis le démarrage de l’application. La plus récente d’abord :
   *[other] { $count } requêtes ont reçu une réponse depuis le démarrage de l’application. Les dernières, la plus récente d’abord :
}
micros = { $micros } µs
outcome-kept = gardée
outcome-refused = refusée
outcome-failed = échouée
outcome-panicked = en panique
heard-begun = La requête a commencé, avant que Bails la lise.
heard-resolved = Bails l’a résolue : { $what }.
heard-making = Une nouvelle visite va créer la page { $page }.
heard-made = La visite a créé la version { $version }.
heard-reopening = La version { $version } va être affichée de nouveau.
heard-loaded = La version { $version } a été ouverte, et ses données chargées.
heard-handling = L’événement { $event } de { $component } va s’exécuter.
heard-refused = L’écouteur des pages a refusé l’événement de { $component }.
heard-handled = Son gestionnaire s’est exécuté, et { $changed ->
    [yes] a changé l’état de la page.
   *[no] a laissé l’état de la page tel quel.
}
heard-saved = La version { $version } a été enregistrée.
heard-render-started-page = La page commence à s’afficher, en entier.
heard-render-started-ajax = Les composants que la réponse met à jour commencent à s’afficher.
heard-render-finished-page = La page s’est affichée.
heard-render-finished-ajax = Les composants se sont affichés.
heard-expired = La version demandée n’était plus là.
heard-completing = Le travail de la requête a réussi, et va être gardé.
heard-failed = La requête a échoué, avec la réponse { $status }.
for-page = la page { $page } à { $route }
for-event = l’événement { $event } de { $component } sur { $page }
for-component-resource = la ressource { $resource } de { $component } sur { $page }
for-resource = la ressource { $resource } à { $route }
for-download = un téléchargement
for-asset = un des fichiers de Bails
for-push = le flux d’envois de la page
for-socket = le socket de la page
for-csp-report = un rapport de la politique de sécurité du contenu
for-not-found = rien : aucune page n’est là
for-other = autre chose
