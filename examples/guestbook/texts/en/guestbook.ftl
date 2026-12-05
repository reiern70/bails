# The texts of guestbook.html in English.

title = Guestbook
count =
    { $count ->
        [one] One entry
       *[other] { $count } entries
    }
empty = No one has written yet.
remove = Remove
newer = Newer
older = Older
position = Page { $page } of { $pages }
download = Download the entries as JSON

form-name-label = Name
form-message-label = Message
form-name-required = Please write your name.
form-message-required = Please write a message.
sign = Sign the guestbook
thanks = Thank you for writing, { $name }!
