# The application's texts in English: what the page says of what the listeners heard, of the sessions
# and of the requests.

sessions-live = { $count ->
    [0] No session is kept now.
    [one] One session is kept now.
   *[other] { $count } sessions are kept now.
}
signed-in = You are signed in as { $user }.
signed-out = You are not signed in.
answered = { $count ->
    [0] No request answered yet.
    [one] One request answered since the application started. The newest first:
   *[other] { $count } requests answered since the application started. The last ones, the newest first:
}
micros = { $micros } µs
outcome-kept = kept
outcome-refused = refused
outcome-failed = failed
outcome-panicked = panicked
heard-begun = The request began, before Bails read it.
heard-resolved = Bails resolved it: { $what }.
heard-making = A fresh visit is about to make the page { $page }.
heard-made = The visit made version { $version }.
heard-reopening = Version { $version } is about to be shown again.
heard-loaded = Version { $version } was opened, and its data loaded.
heard-handling = The event { $event } of { $component } is about to run.
heard-refused = The page listener refused the event of { $component }.
heard-handled = Its handler ran, and { $changed ->
    [yes] changed the page's state.
   *[no] left the page's state as it was.
}
heard-saved = Version { $version } was saved.
heard-render-started-page = The page starts to render, whole.
heard-render-started-ajax = The components the answer updates start to render.
heard-render-finished-page = The page rendered.
heard-render-finished-ajax = The components rendered.
heard-expired = The version asked for was gone.
heard-completing = The request's work succeeded, and is about to be kept.
heard-failed = The request failed, answered with { $status }.
for-page = the page { $page } at { $route }
for-event = the event { $event } of { $component } on { $page }
for-component-resource = the resource { $resource } of { $component } on { $page }
for-resource = the resource { $resource } at { $route }
for-download = a download
for-asset = one of Bails' assets
for-push = the page's stream of pushes
for-socket = the page's socket
for-csp-report = a report of the Content Security Policy
for-not-found = nothing: no page is there
for-other = something else
