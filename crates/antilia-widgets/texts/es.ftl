### The texts of the widgets of Advanced Widgets in Spanish, which an application adds to its own with
### `Texts::builder().widget_texts(&["es"])`. Each key starts with `antilia-` and the widget's name. They are worded
### as Advanced Widgets words them, and as Wicket does those Advanced Widgets takes from it.

## The copy button (#61).

# What screen readers read once the button copied its text.
antilia-clipboard-copied = Copiado

## The data table (#62).

# The rows shown, among those the filter keeps: Wicket's NavigatorLabel.
antilia-table-rows = Mostrando de { $from } a { $to } de { $of }
# Wicket's datatable.no-records-found.
antilia-table-no-rows = No se encontraron registros
antilia-table-rows-error = No se pudieron cargar las filas.
# The buttons of the pages: Wicket's PagingNavigator.
antilia-table-first = Ir a primera página
antilia-table-previous = Ir a página anterior
antilia-table-next = Ir a página siguiente
antilia-table-last = Ir a última página
antilia-table-confirm = Confirmar
antilia-table-cancel = Cancelar
antilia-table-select-row = Seleccionar la fila
antilia-table-select-page = Seleccionar todas las filas de esta página
antilia-table-more = Mostrar más
antilia-table-page = Ir a la página { $page }
antilia-table-rows-per-page = Filas por página
antilia-table-selected-count = { $count } seleccionados
antilia-table-clear-selection = Quitar la selección
antilia-table-page-selected = Las { $count } filas de esta página están seleccionadas.
antilia-table-select-all = Seleccionar las { $total } filas
antilia-table-all-selected = Las { $total } filas están seleccionadas.
antilia-table-columns = Columnas
antilia-table-apply = Aplicar
antilia-table-export-csv = Exportar a CSV
antilia-table-export-xlsx = Exportar a Excel
antilia-table-export-most = { $label } (solo las primeras { $count } filas)
antilia-table-move-column = Mover la columna: arrástrela o use las teclas de flecha
antilia-table-resize-column = Cambiar el ancho de la columna

## The drop-down (#64).

antilia-dropdown-placeholder = Elija…
antilia-dropdown-filter = Filtrar…
antilia-dropdown-no-match = Sin resultados
antilia-dropdown-more = +{ $count } más
antilia-dropdown-remove = Quitar { $choice }


## The palette (#403).

antilia-palette-available-title = Disponibles
antilia-palette-selected-title = Seleccionados
antilia-palette-add = Añadir
antilia-palette-add-all = Añadir todos
antilia-palette-remove = Quitar
antilia-palette-remove-all = Quitar todos
antilia-palette-up = Subir
antilia-palette-down = Bajar
antilia-palette-filter = Filtrar…
antilia-palette-empty = Nada aquí

## The date picker (#64).

antilia-datepicker-symbols = dd mm aaaa hh mm
antilia-datepicker-open = Elegir fecha
antilia-datepicker-open-time = Elegir fecha y hora
antilia-datepicker-previous-month = Mes anterior
antilia-datepicker-next-month = Mes siguiente
antilia-datepicker-previous-year = Año anterior
antilia-datepicker-next-year = Año siguiente
antilia-datepicker-previous-years = Años anteriores
antilia-datepicker-next-years = Años siguientes
antilia-datepicker-choose-month = Elegir mes
antilia-datepicker-choose-year = Elegir año
antilia-datepicker-today = Hoy
antilia-datepicker-now = Ahora
antilia-datepicker-clear = Borrar
antilia-datepicker-close = Cerrar
antilia-datepicker-hour = Hora
antilia-datepicker-minute = Minuto
antilia-datepicker-months = enero, febrero, marzo, abril, mayo, junio, julio, agosto, septiembre, octubre, noviembre, diciembre
antilia-datepicker-months-short = ene, feb, mar, abr, may, jun, jul, ago, sept, oct, nov, dic
antilia-datepicker-weekdays = domingo, lunes, martes, miércoles, jueves, viernes, sábado
antilia-datepicker-weekdays-short = dom, lun, mar, mié, jue, vie, sáb
antilia-datepicker-am = a. m.
antilia-datepicker-pm = p. m.
antilia-datepicker-pattern = dd/MM/yyyy
antilia-datepicker-pattern-time = dd/MM/yyyy, HH:mm
antilia-datepicker-pattern-time-12 = dd/MM/yyyy, hh:mm a
antilia-datepicker-day-label = { $weekday }, { $day } de { $month } de { $year }
antilia-datepicker-month-title = { $month } de { $year }
antilia-datepicker-years-title = { $first } – { $last }
antilia-datepicker-too-early = { $label } debe ser el { $min } o después.
antilia-datepicker-too-late = { $label } debe ser el { $max } o antes.
antilia-timefield-too-early = { $label } debe ser { $min } o después.
antilia-timefield-too-late = { $label } debe ser { $max } o antes.
antilia-datepicker-twice = { $label }: { $time } ocurre dos veces en la zona horaria { $zone } por el cambio de hora; elige cuál de las dos, u otro momento.
antilia-datepicker-never = { $label }: { $time } no existe en la zona horaria { $zone } por el cambio de hora; elige otro momento.

## The auto-complete and the chips (#64).

antilia-autocomplete-placeholder = Escriba para buscar…
antilia-autocomplete-no-match = Sin resultados
antilia-autocomplete-searching = Buscando…
antilia-autocomplete-remove = Quitar { $choice }
antilia-autocomplete-too-many = Como mucho { $max } valores.

## The dialog (#63).

# The title of the button closing a dialog, unless its template gives one: Advanced Widgets' Modal.close.
antilia-dialog-close = Cerrar
antilia-dialog-discard-title = ¿Descartar los cambios?
antilia-dialog-discard-message = Los cambios no están guardados.
antilia-dialog-keep = Seguir editando
antilia-dialog-discard = Descartar
antilia-floating-panel-close = Cerrar
antilia-popover-close = Cerrar

## The notifications (#63), Advanced Widgets' Notifications.*.

# The title of the button closing a notification.
antilia-notifications-close = Cerrar
# The name of the stacks, for screen readers.
antilia-notifications-label = Notificaciones
# The titles of the levels, for the notifications without one of their own, such as the page's feedback messages.
antilia-notifications-success = Éxito
antilia-notifications-error = Error
antilia-notifications-warning = Advertencia
antilia-notifications-info = Información

## The uploader (#66).

antilia-uploader-list = Subidas
antilia-uploader-queued = Esperando su turno
antilia-uploader-ready = Listo para enviar
antilia-uploader-starting = Empezando…
antilia-uploader-sent = { $sent } de { $size }
antilia-uploader-rate = { $rate }/s
antilia-uploader-remaining = quedan { $time }
antilia-uploader-paused = En pausa en { $sent } de { $size }
antilia-uploader-retrying = Se cortó la conexión, se reintenta en { $time }
antilia-uploader-offline = Sin conexión: sigue en cuanto vuelva la red
antilia-uploader-interrupted = Detenido en { $sent } de { $size }: elija el archivo otra vez para seguir
antilia-uploader-disconnected = Conexión perdida en { $sent } de { $size }: esperando a que vuelva
antilia-uploader-done = Subido { $size }
antilia-uploader-failed = La subida falló
antilia-uploader-lost = Se cortó la conexión con el servidor
antilia-uploader-server-error = El servidor rechazó la subida ({ $status })
antilia-uploader-processing = Enviado { $size }, el servidor recibe los archivos…
antilia-uploader-blocked = Espere a que termine la subida: la petición se detuvo
antilia-uploader-canceled = Cancelado
antilia-uploader-too-large = Mayor que { $size }, el máximo para un archivo
antilia-uploader-pause = Pausar { $file }
antilia-uploader-resume = Reanudar { $file }
antilia-uploader-start = Iniciar { $file }
antilia-uploader-cancel = Cancelar { $file }
antilia-uploader-remove = Quitar { $file } de la lista
antilia-uploader-pause-all = Pausar todo
antilia-uploader-resume-all = Reanudar todo
antilia-uploader-clear-finished = Quitar los terminados
antilia-uploader-reconnected = La conexión ha vuelto. ¿Reanudar las subidas?
antilia-uploader-recalled = Las subidas que empezó antes no terminaron. ¿Continuarlas? Elija otra vez sus archivos.
antilia-uploader-resume-uploads = Reanudar
antilia-uploader-cancel-uploads = Cancelar
antilia-uploader-continue-uploads = Continuar
antilia-uploader-discard-uploads = Descartar
antilia-uploader-continue-file = Continuar { $file }: elíjalo otra vez
antilia-picker-choose = Elegir un archivo…
antilia-picker-choose-many = Elegir archivos…
antilia-picker-drop = Arrastre un archivo aquí o
antilia-picker-drop-many = Arrastre archivos aquí o
antilia-picker-browse = examine
antilia-picker-none = Ningún archivo elegido
antilia-picker-clear = Quitar
antilia-picker-rejected = No admitidos: { $file }
antilia-picker-chosen = { $count } archivos, { $size }
antilia-picker-too-large = { $file }: más de { $size }, lo máximo por archivo
antilia-picker-too-many = { $count } archivos, más de los { $most } que se envían de una vez
antilia-picker-too-much = { $size } en total, más de los { $most } que se envían de una vez
antilia-picker-remove = Quitar { $file }
antilia-upload-too-large = Mayor que { $size }, el máximo para un archivo.
antilia-upload-too-many =
    { $count ->
        [one] Un archivo como mucho: quítelo antes.
       *[other] { $count } archivos como mucho: quite uno antes.
    }
antilia-upload-too-many-at-once = Como mucho { $count } subidas a la vez: termine o cancele una antes.
antilia-upload-wrong-type = El archivo no es de un tipo que admita este campo.
antilia-upload-none = Ningún archivo elegido.
antilia-upload-too-much = Los archivos pesan en total más de { $total }, lo máximo de una vez.
antilia-upload-grant = Esta página es demasiado antigua para continuar la subida: vuelva a cargarla.
antilia-upload-no-room = El servidor no tiene sitio para el archivo ahora: inténtelo más tarde.
antilia-upload-lost = El servidor ya no tiene la subida: elija el archivo otra vez.
antilia-upload-missing = Una subida no terminó o ya no está: elija su archivo otra vez.

## The tabs (#65).

# The button that opens the menu of all tabs, when they do not fit: TabsOverflowMenuBehavior.
antilia-tabs-all = Todas las pestañas
antilia-tabs-close = Cerrar
antilia-tabs-close-tab = Cerrar { $tab }
antilia-tabs-modified = Cambios sin guardar
antilia-tabs-close-modified-title = ¿Cerrar { $tab }?
antilia-tabs-close-modified = Los cambios en { $tab } no se han guardado. ¿Cerrar la pestaña y perderlos?
antilia-tabs-discard = Cerrar y perderlos
antilia-tabs-keep = Dejarla abierta

antilia-tree-expand = Expandir
antilia-tree-collapse = Contraer
antilia-tree-empty = Nada que mostrar
antilia-tree-loading = Cargando…

antilia-infinite-list-loading = Cargando…
antilia-infinite-list-end = Se muestran los { $count }
antilia-infinite-list-most = Se muestran los primeros { $shown } de { $count }
antilia-infinite-list-empty = Nada que mostrar
antilia-infinite-list-more = Mostrar más
antilia-infinite-list-earlier = Mostrar anteriores

## The breadcrumb (#117): its name, and the button showing the crumbs hidden.

antilia-breadcrumb-label = Ruta de navegación
antilia-breadcrumb-more = Mostrar toda la ruta ({ $count } más)
## The split panel (#115): its divider and the buttons on it.

antilia-split-divider = Arrastre o use las flechas para cambiar el tamaño de los paneles
antilia-split-collapse-left = Ocultar el panel izquierdo
antilia-split-collapse-right = Ocultar el panel derecho
antilia-split-collapse-top = Ocultar el panel superior
antilia-split-collapse-bottom = Ocultar el panel inferior
antilia-split-restore = Mostrar ambos paneles

## The resizable elements (#417): the handle.

antilia-resizable-handle = Arrastre o use las flechas para cambiar el tamaño

## The throttle (#419): a session's slowdown, and the button that opens it.

antilia-throttle-delay = Retardo de Ajax
antilia-throttle-upload = Velocidad de subida
antilia-throttle-hint = Solo para esta sesión, el servidor espera antes de cada petición Ajax y lee los archivos enviados a la velocidad elegida: la página como en una red lenta.
antilia-throttle-timerless = El servidor no tiene temporizador: nada se ralentiza.
antilia-throttle-delay-none = Ninguno
antilia-throttle-delay-half-second = 0,5 s
antilia-throttle-delay-second = 1 s
antilia-throttle-delay-two-seconds = 2 s
antilia-throttle-delay-five-seconds = 5 s
antilia-throttle-upload-full = Velocidad máxima
antilia-throttle-upload-megabyte = 1 MB/s
antilia-throttle-upload-quarter-megabyte = 256 kB/s
antilia-throttle-upload-slow = 64 kB/s
antilia-throttle-button = Ralentizar Ajax y subidas
antilia-throttle-title = Ralentizar
antilia-throttle-state-delay = Ajax +{ $delay }
antilia-throttle-state-upload = Subidas { $speed }

## The menu (#113).

# The accessible name of the menu bar, which a page names its own way for one menu.
antilia-menu-label = Menú

## The wizard (#65).

# Its buttons: the step before, the step after, and the end, on the last step.
antilia-wizard-previous = Anterior
antilia-wizard-next = Siguiente
antilia-wizard-finish = Finalizar
antilia-wizard-cancel = Cancelar
antilia-wizard-first = Primero
antilia-wizard-last = Último
antilia-wizard-steps = Pasos

## The CRUD panel (#155).

# The search of the toolbar, its field's label for screen readers and its button, and the button of a new record.
antilia-crud-search-label = Buscar
antilia-crud-search = Buscar
antilia-crud-filters = { $count ->
    [0] Filtros
   *[other] Filtros ({ $count })
}
antilia-crud-filter = Filtrar
antilia-crud-filter-clear = Limpiar
antilia-crud-filter-from = Desde
antilia-crud-filter-to = Hasta
antilia-crud-filter-any = Cualquiera
antilia-crud-filter-yes = Sí
antilia-crud-filter-no = No
antilia-crud-saved-view-name = Nombre de la vista
antilia-crud-saved-view-shared = Compartida con otros
antilia-crud-saved-view-save = Guardar vista
antilia-crud-saved-view-saved = Se guardó la vista «{ $view }».
antilia-crud-saved-view-not-saved = No se guardó la vista: inicia sesión, dale un nombre o borra antes una de tus vistas.
antilia-crud-saved-view-deleted = Se borró la vista «{ $view }».
antilia-crud-saved-view-gone = Esta vista ya no existe.
antilia-crud-saved-view-shared-mark = compartida
antilia-crud-saved-view-delete = Borrar
antilia-crud-facets = Acotar
antilia-crud-facets-apply = Aplicar
antilia-crud-facets-more = Más
antilia-crud-facets-less = Menos
antilia-crud-facets-clear = Quitar todo
antilia-crud-facets-remove = Quitar
antilia-crud-facets-search = Buscar entre los valores
antilia-crud-facets-pick = Elegir…
antilia-crud-pick-confirm = Elegir
antilia-crud-new = Nuevo
# The column of the rows' actions, and the actions.
antilia-crud-actions = Acciones
antilia-crud-edit = Editar
antilia-crud-delete = Eliminar
# The dialog that creates or edits a record, and its buttons.
antilia-crud-new-title = Nuevo registro
antilia-crud-edit-title = Editar registro
antilia-crud-edit-title-record = Editar { $record }
antilia-crud-save = Guardar
antilia-crud-cancel = Cancelar
# The dialog that asks before deleting a record; `-record` when the application names it.
antilia-crud-delete-title = Eliminar registro
antilia-crud-delete-question = ¿Eliminar este registro? No se puede deshacer.
antilia-crud-delete-question-record = ¿Eliminar «{ $record }»? No se puede deshacer.
# What the panel did.
antilia-crud-added = Se agregó el registro.
antilia-crud-added-record = Se agregó «{ $record }».
antilia-crud-saved = Se guardó el registro.
antilia-crud-saved-record = Se guardó «{ $record }».
antilia-crud-deleted = Se eliminó el registro.
antilia-crud-deleted-record = Se eliminó «{ $record }».
# A record changed by someone else since it was read is neither saved nor deleted.
antilia-crud-changed = Otra persona cambió este registro después de que usted lo abrió, así que no se guardó. Ciérrelo y ábralo de nuevo para ver sus cambios.
antilia-crud-delete-changed = Otra persona cambió este registro después de que usted pidió eliminarlo, así que no se eliminó.
antilia-crud-taken = Otro registro ya tiene esta clave, así que no se agregó.
antilia-crud-refused = La base de datos rechazó este registro, así que no se guardó. Revise sus valores e inténtelo de nuevo.
# What the database refused, by the kind of constraint: at the fields it is about, or above the form.
antilia-crud-refused-unique = Otro registro ya tiene un valor que debe ser único, así que este registro no se guardó.
antilia-crud-refused-reference = El registro al que este se refiere no existe, así que no se guardó. Elija otro.
antilia-crud-refused-check = La base de datos no acepta este valor, así que el registro no se guardó. Revíselo e inténtelo de nuevo.
antilia-crud-refused-required = Falta un valor que la base de datos necesita, así que el registro no se guardó.
antilia-crud-delete-refused = La base de datos rechazó eliminar este registro, así que no se eliminó. Puede que otros registros aún se refieran a él.
# A row that is no longer in the list: deleted since, or a key the list did not show.
antilia-crud-gone = Este registro ya no está en la lista. Se cargó la lista de nuevo.

## The themes (#223), Advanced Widgets' ThemeChoice.

# The label of the choice, and the label of each theme: the browser's light or dark one, then Advanced Widgets'.
antilia-theme-choice = Tema
antilia-theme-browser = Automático (claro u oscuro)
antilia-theme-default = Predeterminado (naranja)
antilia-theme-blue = Azul
antilia-theme-red = Rojo
antilia-theme-grey = Gris
antilia-theme-green = Verde
antilia-theme-navy = Azul marino
antilia-theme-light-blue = Azul claro
antilia-theme-magenta = Magenta
antilia-theme-rose = Rosa
antilia-theme-dark = Oscuro
antilia-theme-bootstrap = Bootstrap
antilia-theme-bootstrap-dark = Bootstrap (oscuro)

## The looks (#223), Advanced Widgets' LookChoice.

# The label of the choice, and the label of each look: the widgets' own, then those of a framework of CSS.
antilia-look-choice = Estilo
antilia-look-antilia = Antilia
antilia-look-bootstrap = Bootstrap
antilia-look-daisyui = daisyUI

## The theme editor (#231), Advanced Widgets' ThemeEditorPanel.

antilia-theme-editor-start = Partir de
antilia-theme-editor-again = Empezar de nuevo
antilia-theme-editor-scheme = Colores
antilia-theme-editor-light = Claros
antilia-theme-editor-dark = Oscuros
antilia-theme-editor-name = Nombre
antilia-theme-editor-class = Nombre de la clase
antilia-theme-editor-apply = Aplicar
antilia-theme-editor-pick = Elegir el color de { $property }
antilia-theme-editor-css = La hoja de estilo de su tema
antilia-theme-editor-rust = Su tema en Rust
antilia-theme-editor-download-css = Descargar el CSS
antilia-theme-editor-download-rust = Descargar el Rust
antilia-theme-editor-copy-css = Copiar el CSS
antilia-theme-editor-copy-rust = Copiar el Rust
antilia-theme-editor-yours = Su tema:
antilia-theme-editor-copy = Copiar al portapapeles
antilia-theme-editor-contrast = { $foreground } sobre { $background } tiene un contraste de { $ratio }:1, menos que el { $needed }:1 que pide WCAG.
antilia-theme-editor-contrast-fine = Todo texto tiene el contraste que pide WCAG.
antilia-theme-editor-empty = Escriba un valor.
antilia-theme-editor-too-long = El valor es demasiado largo.
antilia-theme-editor-not-a-color = Esto no es un color: escriba #rrggbb, rgb(…), hsl(…) o transparent.
antilia-theme-editor-out-of-range = Un número está fuera de su rango.
antilia-theme-editor-not-a-shadow = Esto no es una sombra: escriba longitudes y un color, como 0 1px 3px rgba(0, 0, 0, 0.2), o none.
antilia-theme-editor-refused = Use solo minúsculas, dígitos y guiones.
antilia-theme-editor-taken = Un tema de Advanced Widgets ya lo tiene.
antilia-theme-editor-property-primary = encabezados, la barra de una barra de progreso
antilia-theme-editor-property-primary-dark = bordes y degradados junto al color principal
antilia-theme-editor-property-on-primary = texto sobre el color principal
antilia-theme-editor-property-accent = enlaces, foco e indicadores de arrastre
antilia-theme-editor-property-text = texto
antilia-theme-editor-property-surface = fondo del contenido, como las filas
antilia-theme-editor-property-surface-alt = fondo alterno, como una fila de cada dos
antilia-theme-editor-property-hover = fondo del contenido bajo el puntero
antilia-theme-editor-property-selected = fondo del contenido seleccionado
antilia-theme-editor-property-highlight = fondo de los avisos
antilia-theme-editor-property-toolbar = fondo de las barras de herramientas
antilia-theme-editor-property-border = bordes
antilia-theme-editor-property-progress = la parte llena de una barra de progreso
antilia-theme-editor-property-progress-dark = el final del degradado de la parte llena
antilia-theme-editor-property-track = la parte vacía de una barra de progreso
antilia-theme-editor-property-veil = el oscurecimiento sobre el contenido bloqueado por un velo o un diálogo
antilia-theme-editor-property-color-scheme = el esquema de color de los controles de formulario
antilia-theme-editor-property-success = el color de lo que salió bien, como una notificación de éxito
antilia-theme-editor-property-error = el color de lo que salió mal, como una notificación de error
antilia-theme-editor-property-warning = el color de lo que pide atención, como una advertencia
antilia-theme-editor-property-info = el color de la información, como una notificación de información
antilia-theme-editor-property-page = el fondo de la página, alrededor del contenido
antilia-theme-editor-property-nav = el fondo de la navegación, como una barra lateral
antilia-theme-editor-property-primary-soft = un tono suave del color primario, detrás del elemento actual de un menú
antilia-theme-editor-property-primary-text = el color primario como texto, como el elemento actual de un menú o el texto de un chip
antilia-theme-editor-property-muted = el texto secundario, como ayudas y etiquetas
antilia-theme-editor-property-accent-hover = los enlaces bajo el puntero
antilia-theme-editor-property-shadow = la sombra del contenido elevado, como las tarjetas
antilia-theme-editor-property-focus = el anillo alrededor de un control con el foco

## The desktop (#418): its taskbar, its windows' buttons, its menus and its dialogs.

antilia-desktop-taskbar = Ventanas
antilia-desktop-move = Mover la barra de tareas: arrástrela o pulse una flecha
antilia-desktop-menu = Todas las ventanas
antilia-desktop-new-window = Abrir una ventana
antilia-desktop-panes = Escritorios
antilia-desktop-default-pane = Principal
antilia-desktop-new-pane = Nuevo escritorio
antilia-desktop-new-pane-name = Escritorio { $number }
antilia-desktop-rename-pane = Renombrar el escritorio
antilia-desktop-rename-pane-title = Renombrar { $pane }
antilia-desktop-remove-pane = Quitar el escritorio
antilia-desktop-pane-name = Nombre
antilia-desktop-move-to-pane = Mover a otro escritorio
antilia-desktop-move-to-new-pane = Nuevo escritorio…
antilia-desktop-minimize = Minimizar
antilia-desktop-maximize = Maximizar
antilia-desktop-restore = Restaurar
antilia-desktop-close = Cerrar
antilia-desktop-grid = Organizar las ventanas en mosaico
antilia-desktop-columns = Ventanas una al lado de otra
antilia-desktop-rows = Ventanas una encima de otra
antilia-desktop-cascade = Ventanas en cascada
antilia-desktop-expand = Ocupar la página
antilia-desktop-collapse = Volver a la página
antilia-desktop-open-windows = Abiertas
antilia-desktop-closed-windows = Cerradas
antilia-desktop-close-modified-title = ¿Cerrar { $window }?
antilia-desktop-close-modified = Los cambios en { $window } no se han guardado. ¿Cerrar la ventana y perderlos?
antilia-desktop-discard = Cerrar y perderlos
antilia-desktop-keep = Dejarla abierta
antilia-desktop-ok = Aceptar
antilia-desktop-cancel = Cancelar

## The code editor (#421): its handle, and CodeMirror's phrases.

antilia-code-editor-resize = Arrastre, o use las flechas, para cambiar el tamaño del editor
antilia-code-editor-find = Buscar
antilia-code-editor-replace = Reemplazar
antilia-code-editor-next = siguiente
antilia-code-editor-previous = anterior
antilia-code-editor-all = todas
antilia-code-editor-match-case = mayúsculas y minúsculas
antilia-code-editor-regexp = expresión regular
antilia-code-editor-by-word = palabra completa
antilia-code-editor-replace-one = reemplazar
antilia-code-editor-replace-all = reemplazar todas
antilia-code-editor-close = cerrar
antilia-code-editor-current-match = coincidencia actual
antilia-code-editor-on-line = en la línea
antilia-code-editor-replaced-matches = $ coincidencias reemplazadas
antilia-code-editor-replaced-match = coincidencia reemplazada en la línea $
antilia-code-editor-go-to-line = Ir a la línea
antilia-code-editor-go = ir
antilia-code-editor-control-character = Carácter de control
antilia-code-editor-selection-deleted = Selección borrada
antilia-code-editor-folded-code = código plegado
antilia-code-editor-unfold = desplegar
antilia-code-editor-fold-line = Plegar la línea
antilia-code-editor-unfold-line = Desplegar la línea
antilia-code-editor-folded-lines = Líneas plegadas
antilia-code-editor-unfolded-lines = Líneas desplegadas
antilia-code-editor-to = a
antilia-code-editor-diagnostics = Diagnósticos
antilia-code-editor-no-diagnostics = Sin diagnósticos
antilia-code-editor-errors = Errores en el texto
antilia-json-end = Línea { $line }, columna { $column }: el JSON termina antes de tiempo.
antilia-json-value = Línea { $line }, columna { $column }: se esperaba un valor, no { $found }.
antilia-json-name = Línea { $line }, columna { $column }: se esperaba un nombre entre comillas dobles, no { $found }.
antilia-json-colon = Línea { $line }, columna { $column }: se esperaba ':', no { $found }.
antilia-json-object-next = Línea { $line }, columna { $column }: se esperaba ',' o '{"}"}', no { $found }.
antilia-json-array-next = Línea { $line }, columna { $column }: se esperaba ',' o ']', no { $found }.
antilia-json-trailing = Línea { $line }, columna { $column }: tras el valor no debería seguir nada, pero sigue { $found }.
antilia-json-string = Línea { $line }, columna { $column }: { $found } no se admite aquí en una cadena.
antilia-json-number = Línea { $line }, columna { $column }: el número no es válido en { $found }.
antilia-markdown-preview-label = Vista previa
antilia-markdown-preview-placeholder = Nada que previsualizar

## The rich text editor (#422): its toolbars, their menus and forms, its count and its errors.

antilia-rich-text-editor-tool-heading = Estilo de texto
antilia-rich-text-editor-tool-bold = Negrita
antilia-rich-text-editor-tool-italic = Cursiva
antilia-rich-text-editor-tool-underline = Subrayado
antilia-rich-text-editor-tool-strike = Tachado
antilia-rich-text-editor-tool-code = Código
antilia-rich-text-editor-tool-superscript = Superíndice
antilia-rich-text-editor-tool-subscript = Subíndice
antilia-rich-text-editor-tool-text-color = Color del texto
antilia-rich-text-editor-tool-text-background = Color de fondo
antilia-rich-text-editor-tool-link = Enlace
antilia-rich-text-editor-tool-bullet-list = Lista con viñetas
antilia-rich-text-editor-tool-ordered-list = Lista numerada
antilia-rich-text-editor-tool-task-list = Lista de tareas
antilia-rich-text-editor-tool-blockquote = Cita
antilia-rich-text-editor-tool-code-block = Bloque de código
antilia-rich-text-editor-tool-horizontal-rule = Línea horizontal
antilia-rich-text-editor-tool-table = Tabla
antilia-rich-text-editor-tool-image = Imagen
antilia-rich-text-editor-tool-align-left = Alinear a la izquierda
antilia-rich-text-editor-tool-align-center = Centrar
antilia-rich-text-editor-tool-align-right = Alinear a la derecha
antilia-rich-text-editor-tool-align-justify = Justificar
antilia-rich-text-editor-tool-clear-formatting = Quitar formato
antilia-rich-text-editor-tool-undo = Deshacer
antilia-rich-text-editor-tool-redo = Rehacer
antilia-rich-text-editor-paragraph = Párrafo
antilia-rich-text-editor-plain-code = Texto sin formato
antilia-rich-text-editor-heading = Encabezado { $level }
antilia-rich-text-editor-default-color = Predeterminado
antilia-rich-text-editor-no-background = Ninguno
antilia-rich-text-editor-recent-colors = Recientes
antilia-rich-text-editor-color-gray = Gris
antilia-rich-text-editor-color-brown = Marrón
antilia-rich-text-editor-color-red = Rojo
antilia-rich-text-editor-color-orange = Naranja
antilia-rich-text-editor-color-yellow = Amarillo
antilia-rich-text-editor-color-lime = Lima
antilia-rich-text-editor-color-green = Verde
antilia-rich-text-editor-color-teal = Verde azulado
antilia-rich-text-editor-color-cyan = Cian
antilia-rich-text-editor-color-blue = Azul
antilia-rich-text-editor-color-indigo = Índigo
antilia-rich-text-editor-color-purple = Morado
antilia-rich-text-editor-color-pink = Rosa
antilia-rich-text-editor-table-insert = Insertar tabla
antilia-rich-text-editor-table-row-before = Insertar fila arriba
antilia-rich-text-editor-table-row-after = Insertar fila abajo
antilia-rich-text-editor-table-row-delete = Eliminar fila
antilia-rich-text-editor-table-column-before = Insertar columna antes
antilia-rich-text-editor-table-column-after = Insertar columna después
antilia-rich-text-editor-table-column-delete = Eliminar columna
antilia-rich-text-editor-table-header-row = Fila de encabezado
antilia-rich-text-editor-table-delete = Eliminar tabla
antilia-rich-text-editor-link-address = Dirección
antilia-rich-text-editor-link-new-tab = Abrir en una pestaña nueva
antilia-rich-text-editor-link-invalid = Los enlaces solo llevan a direcciones web o de correo.
antilia-rich-text-editor-link-remove = Quitar enlace
antilia-rich-text-editor-image-address = Dirección de la imagen
antilia-rich-text-editor-image-text = Texto para lectores de pantalla
antilia-rich-text-editor-image-invalid = Esta dirección de imagen no está permitida.
antilia-rich-text-editor-image-remove = Quitar imagen
antilia-rich-text-editor-apply = Aplicar
antilia-rich-text-editor-cancel = Cancelar
antilia-rich-text-editor-toolbar = Formato
antilia-rich-text-editor-bubble = Formato de la selección
antilia-rich-text-editor-characters = { $count } caracteres
antilia-rich-text-editor-character = { $count } carácter
antilia-rich-text-editor-characters-of-limit = { $count } de { $limit } caracteres
antilia-rich-text-editor-words = { $count } palabras
antilia-rich-text-editor-word = { $count } palabra
antilia-rich-text-editor-task = Tarea: { $task }
antilia-rich-text-editor-paste-lost = Se omitió parte de lo pegado: { $lost }.
antilia-rich-text-editor-paste-scripts = scripts
antilia-rich-text-editor-paste-embedded = contenido incrustado
antilia-rich-text-editor-paste-forms = campos de formulario
antilia-rich-text-editor-paste-images = imágenes
antilia-rich-text-editor-paste-tables = tablas
antilia-rich-text-editor-paste-links = enlaces
antilia-rich-text-editor-paste-formatting = formato
antilia-rich-text-editor-resize = Arrastre, o use las flechas, para cambiar el tamaño del editor
antilia-rich-text-editor-rejected = El texto contiene lo que el editor no acepta: { $names }

# The uploads of the rich text editor (#422).
antilia-rich-text-editor-tool-images = Imágenes del texto
antilia-rich-text-editor-tool-stored-image = Insertar imagen del almacén
antilia-rich-text-editor-tool-attachment = Adjuntar un archivo
antilia-rich-text-editor-tool-attachments = Archivos del texto
antilia-rich-text-editor-upload-images = Subir imágenes…
antilia-rich-text-editor-upload-images-title = Subir imágenes
antilia-rich-text-editor-drop-images = Suelte las imágenes aquí
antilia-rich-text-editor-choose-images = Elegir imágenes…
antilia-rich-text-editor-attach-files = Adjuntar archivos…
antilia-rich-text-editor-attach-files-title = Adjuntar archivos
antilia-rich-text-editor-drop-files = Suelte los archivos aquí
antilia-rich-text-editor-choose-files = Elegir archivos…
antilia-rich-text-editor-insert = Insertar
antilia-rich-text-editor-close = Cerrar
antilia-rich-text-editor-upload = Subir
antilia-rich-text-editor-scale-title = Imágenes demasiado grandes
antilia-rich-text-editor-scale-text = Estas imágenes superan los { $most } píxeles. Marque las que quiera reducir; las demás se omiten.
antilia-rich-text-editor-find-images = Nombre de la imagen
antilia-rich-text-editor-uploading = Subiendo { $name }…
antilia-rich-text-editor-attaching = Adjuntando { $name }…
antilia-rich-text-editor-cancel-upload = Cancelar la subida de { $name }
antilia-rich-text-editor-upload-done = Subida
antilia-rich-text-editor-upload-failed = No se pudo subir { $name }.
antilia-rich-text-editor-upload-too-large = { $name } supera los { $size }.
antilia-rich-text-editor-upload-type = { $name } no es una imagen de un tipo que el editor admita: { $types }.
antilia-rich-text-editor-upload-unscanned = { $name } no se pudo comprobar, así que el editor no lo admite.
antilia-rich-text-editor-upload-too-many = Como máximo { $count } imágenes a la vez: { $left } omitidas.
antilia-rich-text-editor-upload-too-big = { $name } mide { $size } píxeles, más de { $most }.
antilia-rich-text-editor-attachment-type = { $name } no es un archivo de un tipo que el editor admita: { $types }.
antilia-rich-text-editor-attach-too-many = Como máximo { $count } archivos a la vez: { $left } omitidos.
antilia-rich-text-editor-remove-file = Quitar { $name }
antilia-rich-text-editor-delete-file = Borrar { $name }
antilia-rich-text-editor-no-images = El texto no tiene imágenes.
antilia-rich-text-editor-no-attachments = El texto no tiene archivos.
antilia-rich-text-editor-the-image = La imagen
antilia-rich-text-editor-the-file = El archivo
antilia-rich-text-editor-finding-images = Buscando…
antilia-rich-text-editor-no-stored-images = No se encontraron imágenes guardadas.
antilia-rich-text-editor-scale-down = Reducir { $name } a { $size }
antilia-rich-text-editor-store-permanently = Guardar de forma permanente
antilia-rich-text-editor-issue-spelling = Ortografía
antilia-rich-text-editor-issue-grammar = Gramática
antilia-rich-text-editor-issue-style = Estilo
antilia-rich-text-editor-issue-replacements = Sustituciones
antilia-rich-text-editor-issue-replace = Sustituir por { $text }
antilia-rich-text-editor-issue-delete = Eliminar
antilia-rich-text-editor-issue-none = Ninguna sugerencia
antilia-rich-text-editor-issue-ignore = Ignorar
antilia-rich-text-editor-issue-close = Cerrar
antilia-rich-text-editor-suggestions = Sugerencias
antilia-rich-text-editor-suggestions-none = No se encontró nada
antilia-rich-text-editor-suggestions-finding = Buscando…
antilia-rich-text-editor-proofread-failed = No se pudo revisar el texto.
antilia-rich-text-editor-suggest-failed = No se pudo encontrar nada.
antilia-rich-text-editor-permanent-failed = No se pudo guardar { $name } de forma permanente.
antilia-chart-empty = No hay registros que dibujar.
antilia-chart-others = Otros
antilia-qr-code = Código QR
antilia-event-calendar-previous = Anterior
antilia-event-calendar-next = Siguiente
antilia-event-calendar-today = Hoy
antilia-event-calendar-month = Mes
antilia-event-calendar-week = Semana
antilia-event-calendar-day = Día
antilia-event-calendar-all-day = Todo el día
antilia-event-calendar-more = { $count } más
antilia-crud-view-table = Tabla
antilia-crud-view-chart = Gráfico
antilia-crud-chart-by = Agrupar por
antilia-crud-chart-by-month = { $column } por mes
antilia-crud-chart-by-year = { $column } por año
antilia-crud-chart-measure = Mostrar
antilia-crud-chart-count = Cantidad
antilia-crud-chart-sum = Suma de { $column }
antilia-crud-chart-average = Promedio de { $column }
antilia-crud-chart-show = Dibujar
antilia-crud-chart-more = Los { $groups } grupos mayores; el resto queda fuera.
antilia-crud-view-groups = Grupos
antilia-crud-groups-show = Mostrar
antilia-crud-groups-rows =
    { $count ->
        [one] Una fila
       *[other] { $count } filas
    }
antilia-crud-groups-empty = No hay registros que agrupar.
antilia-question-confirm = Confirmar
antilia-question-cancel = Cancelar
