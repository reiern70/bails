# The texts of guestbook.html in French.

title = Livre d’or
count =
    { $count ->
        [one] Un message
       *[other] { $count } messages
    }
empty = Personne n’a encore écrit.
remove = Supprimer
newer = Plus récents
older = Plus anciens
position = Page { $page } sur { $pages }
download = Télécharger les messages en JSON

form-name-label = Nom
form-message-label = Message
form-name-required = Indiquez votre nom.
form-message-required = Écrivez un message.
sign = Signer le livre d’or
thanks = Merci de votre message, { $name } !
