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
# The buttons of the pages: Wicket's PagingNavigator.
antilia-table-first = Ir a primera página
antilia-table-previous = Ir a página anterior
antilia-table-next = Ir a página siguiente
antilia-table-last = Ir a última página
antilia-table-select-row = Seleccionar la fila
antilia-table-select-page = Seleccionar todas las filas de esta página

## The drop-down (#64).

antilia-dropdown-placeholder = Elija…
antilia-dropdown-filter = Filtrar…
antilia-dropdown-no-match = Sin resultados
antilia-dropdown-more = +{ $count } más
antilia-dropdown-remove = Quitar { $choice }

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

## The auto-complete and the chips (#64).

antilia-autocomplete-placeholder = Escriba para buscar…
antilia-autocomplete-no-match = Sin resultados
antilia-autocomplete-searching = Buscando…
antilia-autocomplete-remove = Quitar { $choice }

## The dialog (#63).

# The title of the button closing a dialog, unless its template gives one: Advanced Widgets' Modal.close.
antilia-dialog-close = Cerrar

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
antilia-uploader-ready = Listo para enviar
antilia-uploader-queued = Esperando su turno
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
antilia-uploader-canceled = Cancelado
antilia-uploader-too-large = Mayor que { $size }, el máximo para un archivo
antilia-uploader-start = Empezar { $file }
antilia-uploader-pause = Pausar { $file }
antilia-uploader-resume = Reanudar { $file }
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
antilia-picker-chosen = { $count } archivos, { $size }
antilia-picker-clear = Quitar
antilia-picker-rejected = No admitidos: { $file }
antilia-picker-too-large = { $file }: más de { $most }, lo máximo por archivo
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
antilia-upload-grant = Esta página es demasiado antigua para continuar la subida: vuelva a cargarla.
antilia-upload-no-room = El servidor no tiene sitio para el archivo ahora: inténtelo más tarde.
antilia-upload-lost = El servidor ya no tiene la subida: elija el archivo otra vez.
antilia-upload-missing = Una subida no terminó o ya no está: elija su archivo otra vez.

## The tabs (#65).

# The button that opens the menu of all tabs, when they do not fit: TabsOverflowMenuBehavior.
antilia-tabs-all = Todas las pestañas

## The menu (#113).

# The accessible name of the menu bar, which a page names its own way for one menu.
antilia-menu-label = Menú

## The wizard (#65).

# Its buttons: the step before, the step after, and the end, on the last step.
antilia-wizard-previous = Anterior
antilia-wizard-next = Siguiente
antilia-wizard-finish = Finalizar

## The CRUD panel (#155).

# The search of the toolbar, its field's label for screen readers and its button, and the button of a new record.
antilia-crud-search-label = Buscar
antilia-crud-search = Buscar
antilia-crud-new = Nuevo
# The column of the rows' actions, and the actions.
antilia-crud-actions = Acciones
antilia-crud-edit = Editar
antilia-crud-delete = Eliminar
# The dialog that creates or edits a record, and its buttons.
antilia-crud-new-title = Nuevo registro
antilia-crud-edit-title = Editar registro
antilia-crud-save = Guardar
antilia-crud-cancel = Cancelar
# The dialog that asks before deleting a record; `-record` when the application names it.
antilia-crud-delete-title = Eliminar registro
antilia-crud-delete-question = ¿Eliminar este registro?
antilia-crud-delete-question-record = ¿Eliminar «{ $record }»?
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
