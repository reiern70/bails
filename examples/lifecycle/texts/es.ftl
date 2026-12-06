# The application's texts in Spanish: what the page says of what the listeners heard, of the sessions
# and of the requests.

sessions-live = { $count ->
    [0] Ahora no se guarda ninguna sesión.
    [one] Ahora se guarda una sesión.
   *[other] Ahora se guardan { $count } sesiones.
}
signed-in = Ha entrado como { $user }.
signed-out = No ha entrado.
answered = { $count ->
    [0] Aún no se respondió ninguna petición.
    [one] Una petición respondida desde que arrancó la aplicación. La más nueva primero:
   *[other] { $count } peticiones respondidas desde que arrancó la aplicación. Las últimas, la más nueva primero:
}
micros = { $micros } µs
outcome-kept = guardada
outcome-refused = rechazada
outcome-failed = fallida
outcome-panicked = en pánico
heard-begun = La petición empezó, antes de que Bails la leyera.
heard-resolved = Bails la resolvió: { $what }.
heard-making = Una visita nueva va a crear la página { $page }.
heard-made = La visita creó la versión { $version }.
heard-reopening = La versión { $version } va a mostrarse de nuevo.
heard-loaded = La versión { $version } se abrió, y se cargaron sus datos.
heard-handling = El evento { $event } de { $component } va a ejecutarse.
heard-refused = El oyente de las páginas rechazó el evento de { $component }.
heard-handled = Su manejador se ejecutó, y { $changed ->
    [yes] cambió el estado de la página.
   *[no] dejó el estado de la página como estaba.
}
heard-saved = Se guardó la versión { $version }.
heard-render-started-page = La página empieza a mostrarse, entera.
heard-render-started-ajax = Los componentes que la respuesta actualiza empiezan a mostrarse.
heard-render-finished-page = La página se mostró.
heard-render-finished-ajax = Los componentes se mostraron.
heard-expired = La versión pedida ya no estaba.
heard-completing = El trabajo de la petición salió bien, y va a guardarse.
heard-failed = La petición falló, respondida con { $status }.
for-page = la página { $page } en { $route }
for-event = el evento { $event } de { $component } en { $page }
for-component-resource = el recurso { $resource } de { $component } en { $page }
for-resource = el recurso { $resource } en { $route }
for-download = una descarga
for-asset = uno de los archivos de Bails
for-push = el flujo de envíos de la página
for-socket = el socket de la página
for-csp-report = un informe de la política de seguridad de contenido
for-not-found = nada: no hay ninguna página ahí
for-other = otra cosa
