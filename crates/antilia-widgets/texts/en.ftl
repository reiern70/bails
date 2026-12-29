### The texts of the widgets of Advanced Widgets in English, which an application adds to its own with
### `Texts::builder().widget_texts(&["en"])`. Each key starts with `antilia-` and the widget's name. They are worded
### as Advanced Widgets words them, and as Wicket does those Advanced Widgets takes from it.

## The copy button (#61).

# What screen readers read once the button copied its text.
antilia-clipboard-copied = Copied

## The data table (#62).

# The rows shown, among those the filter keeps: Wicket's NavigatorLabel.
antilia-table-rows = Showing { $from } to { $to } of { $of }
# Wicket's datatable.no-records-found.
antilia-table-no-rows = No Records Found
antilia-table-rows-error = The rows could not be loaded.
# The buttons of the pages: Wicket's PagingNavigator.
antilia-table-first = Go to first page
antilia-table-previous = Go to previous page
antilia-table-next = Go to next page
antilia-table-last = Go to last page
antilia-table-confirm = Confirm
antilia-table-cancel = Cancel
antilia-table-select-row = Select row
antilia-table-select-page = Select all rows on this page
# The link of an infinite table that shows its next rows, in a browser without JavaScript.
antilia-table-more = Show more
antilia-table-page = Go to page { $page }
antilia-table-rows-per-page = Rows per page
antilia-table-selected-count = { $count } selected
antilia-table-clear-selection = Clear selection
antilia-table-page-selected = All { $count } rows on this page are selected.
antilia-table-select-all = Select all { $total } rows
antilia-table-all-selected = All { $total } rows are selected.
antilia-table-columns = Columns
antilia-table-apply = Apply
antilia-table-export-csv = Export to CSV
antilia-table-export-xlsx = Export to Excel
antilia-table-export-most = { $label } (only the first { $count } rows)
antilia-table-move-column = Move the column: drag it, or use the arrow keys
antilia-table-resize-column = Resize column

## The drop-down (#64).

# The text while nothing is chosen, the placeholder of the filter, and the text when it matches nothing.
antilia-dropdown-placeholder = Choose…
antilia-dropdown-filter = Filter…
antilia-dropdown-no-match = No matches
# The chip of the chosen options a button has no room for, and the label of the x of a chip.
antilia-dropdown-more = +{ $count } more
antilia-dropdown-remove = Remove { $choice }


## The palette (#403).

# The titles of the lists, the labels of the buttons, the placeholder of the filter and the text of an empty list.
antilia-palette-available-title = Available
antilia-palette-selected-title = Selected
antilia-palette-add = Add
antilia-palette-add-all = Add all
antilia-palette-remove = Remove
antilia-palette-remove-all = Remove all
antilia-palette-up = Move up
antilia-palette-down = Move down
antilia-palette-filter = Filter…
antilia-palette-empty = Nothing here

## The date picker (#64).

# The symbols of the day, month, year, hour and minute, apart by spaces, of which the empty field's text is made.
antilia-datepicker-symbols = dd mm yyyy hh mm
# The label of the button that opens the calendar, of a date and of a date and time.
antilia-datepicker-open = Choose date
antilia-datepicker-open-time = Choose date and time
# The labels of the calendar's buttons and of its time fields.
antilia-datepicker-previous-month = Previous month
antilia-datepicker-next-month = Next month
antilia-datepicker-previous-year = Previous year
antilia-datepicker-next-year = Next year
antilia-datepicker-previous-years = Previous years
antilia-datepicker-next-years = Next years
antilia-datepicker-choose-month = Choose month
antilia-datepicker-choose-year = Choose year
antilia-datepicker-today = Today
antilia-datepicker-now = Now
antilia-datepicker-clear = Clear
antilia-datepicker-close = Close
antilia-datepicker-hour = Hour
antilia-datepicker-minute = Minute
# The names of the months, from January, and of the days of the week, from Sunday, long and short, apart by commas.
antilia-datepicker-months = January, February, March, April, May, June, July, August, September, October, November, December
antilia-datepicker-months-short = Jan, Feb, Mar, Apr, May, Jun, Jul, Aug, Sep, Oct, Nov, Dec
antilia-datepicker-weekdays = Sunday, Monday, Tuesday, Wednesday, Thursday, Friday, Saturday
antilia-datepicker-weekdays-short = Sun, Mon, Tue, Wed, Thu, Fri, Sat
# The words of the morning and of the afternoon of a clock of 12 hours.
antilia-datepicker-am = AM
antilia-datepicker-pm = PM
# How the field writes a date, a date and a time of 24 hours, and of 12 (#229): yyyy is the year, MM the month, dd the
# day, HH the hour of 24, hh of 12, mm the minute and a the word of the morning or of the afternoon.
antilia-datepicker-pattern = MM/dd/yyyy
antilia-datepicker-pattern-time = MM/dd/yyyy, HH:mm
antilia-datepicker-pattern-time-12 = MM/dd/yyyy, hh:mm a
# The name of a day, the title of a month, and the title of the years the calendar shows.
antilia-datepicker-day-label = { $weekday }, { $month } { $day }, { $year }
antilia-datepicker-month-title = { $month } { $year }
antilia-datepicker-years-title = { $first } – { $last }
# A date before the first that can be chosen, or after the last.
antilia-datepicker-too-early = { $label } must be { $min } or later.
antilia-datepicker-too-late = { $label } must be { $max } or earlier.
antilia-timefield-too-early = { $label } must be { $min } or later.
antilia-timefield-too-late = { $label } must be { $max } or earlier.
antilia-datepicker-twice = { $label }: { $time } happens twice in the time zone { $zone }, as the clocks change; choose which of the two, or another time.
antilia-datepicker-never = { $label }: { $time } does not happen in the time zone { $zone }, as the clocks change; choose another time.

## The auto-complete and the chips (#64).

# The text of the empty field, the text when nothing matches, the text while it searches, and the label of the x of a chip.
antilia-autocomplete-placeholder = Type to search…
antilia-autocomplete-no-match = No matches
antilia-autocomplete-searching = Searching…
antilia-autocomplete-remove = Remove { $choice }
antilia-autocomplete-too-many = At most { $max } values.

## The dialog (#63).

# The title of the button closing a dialog, unless its template gives one: Advanced Widgets' Modal.close.
antilia-dialog-close = Close
antilia-dialog-discard-title = Discard the changes?
antilia-dialog-discard-message = The changes are not saved.
antilia-dialog-keep = Keep editing
antilia-dialog-discard = Discard
antilia-floating-panel-close = Close
antilia-popover-close = Close

## The notifications (#63), Advanced Widgets' Notifications.*.

# The title of the button closing a notification.
antilia-notifications-close = Close
# The name of the stacks, for screen readers.
antilia-notifications-label = Notifications
# The titles of the levels, for the notifications without one of their own, such as the page's feedback messages.
antilia-notifications-success = Success
antilia-notifications-error = Error
antilia-notifications-warning = Warning
antilia-notifications-info = Information

## The uploader (#66).

# What its list of files and its states say. Each { $sent } and { $size } is a size, { $rate } a size, { $time } a
# duration, and { $file } a file's name.
antilia-uploader-list = Uploads
antilia-uploader-queued = Waiting for its turn
antilia-uploader-ready = Ready to send
antilia-uploader-starting = Starting…
antilia-uploader-sent = { $sent } of { $size }
antilia-uploader-rate = { $rate }/s
antilia-uploader-remaining = { $time } left
antilia-uploader-paused = Paused at { $sent } of { $size }
antilia-uploader-retrying = The connection broke off, trying again in { $time }
antilia-uploader-offline = Offline: goes on once the network is back
antilia-uploader-interrupted = Stopped at { $sent } of { $size }: choose the file again to go on
antilia-uploader-disconnected = Connection lost at { $sent } of { $size }: waiting for it
antilia-uploader-done = Uploaded { $size }
antilia-uploader-failed = The upload failed
antilia-uploader-lost = The connection to the server broke off
# { $status } is the HTTP status the server answered with.
antilia-uploader-server-error = The server refused the upload ({ $status })
antilia-uploader-processing = Sent { $size }, the server takes the files…
antilia-uploader-blocked = Wait for the upload to end: the request was stopped
antilia-uploader-canceled = Canceled
antilia-uploader-too-large = Larger than { $size }, the most for a file
# The labels of its buttons.
antilia-uploader-pause = Pause { $file }
antilia-uploader-resume = Resume { $file }
antilia-uploader-start = Start { $file }
antilia-uploader-cancel = Cancel { $file }
antilia-uploader-remove = Remove { $file } from the list
antilia-uploader-pause-all = Pause all
antilia-uploader-resume-all = Resume all
antilia-uploader-clear-finished = Clear finished
# What it asks once the connection is back, or of the uploads an earlier visit left unfinished, and its answers.
antilia-uploader-reconnected = The connection is back. Resume the uploads?
antilia-uploader-recalled = Uploads you started earlier did not end. Continue them? Choose their files again.
antilia-uploader-resume-uploads = Resume
antilia-uploader-cancel-uploads = Cancel
antilia-uploader-continue-uploads = Continue
antilia-uploader-discard-uploads = Discard
antilia-uploader-continue-file = Continue { $file }: choose it again
# Its file picker: { $file } is a file's name.
antilia-picker-choose = Choose a file…
antilia-picker-choose-many = Choose files…
antilia-picker-drop = Drop a file here or
antilia-picker-drop-many = Drop files here or
antilia-picker-browse = browse
antilia-picker-none = No file chosen
antilia-picker-clear = Clear
antilia-picker-rejected = Not accepted: { $file }
antilia-picker-chosen = { $count } files, { $size }
antilia-picker-too-large = { $file }: larger than { $size }, the most for a file
antilia-picker-too-many = { $count } files, more than the { $most } sent at once
antilia-picker-too-much = { $size } together, more than the { $most } sent at once
antilia-picker-remove = Remove { $file }
# The refusals of the server, and the errors of the field: { $size } is the most a file may weigh, { $count } the
# most files.
antilia-upload-too-large = Larger than { $size }, the most for a file.
antilia-upload-too-many =
    { $count ->
        [one] One file at most: take it out first.
       *[other] { $count } files at most: take one out first.
    }
antilia-upload-too-many-at-once = { $count } uploads at once at most: finish or cancel one first.
antilia-upload-wrong-type = The file is not of a type this field takes.
antilia-upload-none = No file chosen.
antilia-upload-too-much = The files weigh more than { $total } together, the most sent at once.
antilia-upload-grant = This page is too old to continue the upload: reload it.
antilia-upload-no-room = The server has no room for the file now: try again later.
antilia-upload-lost = The server no longer has the upload: choose the file again.
antilia-upload-missing = An upload is not finished, or no longer there: choose its file again.

## The tabs (#65).

# The button that opens the menu of all tabs, when they do not fit: TabsOverflowMenuBehavior.
antilia-tabs-all = All tabs
antilia-tabs-close = Close
antilia-tabs-close-tab = Close { $tab }
antilia-tabs-modified = Changes not saved
antilia-tabs-close-modified-title = Close { $tab }?
antilia-tabs-close-modified = The changes in { $tab } are not saved. Close the tab and lose them?
antilia-tabs-discard = Close and lose them
antilia-tabs-keep = Keep it open

## The tree (#114) and the tree grid (#416): a branch's toggle, no nodes, and children on their way.

antilia-tree-expand = Expand
antilia-tree-collapse = Collapse
antilia-tree-empty = Nothing to show
antilia-tree-loading = Loading…

## The infinite list (#116): its status below the entries, and the link to the next ones.

antilia-infinite-list-loading = Loading…
antilia-infinite-list-end = All { $count } shown
antilia-infinite-list-most = The first { $shown } of { $count } shown
antilia-infinite-list-empty = Nothing to show
antilia-infinite-list-more = Show more
antilia-infinite-list-earlier = Show earlier

## The breadcrumb (#117): its name, and the button showing the crumbs hidden.

antilia-breadcrumb-label = Breadcrumb
antilia-breadcrumb-more = Show the whole path ({ $count } more)
## The split panel (#115): its divider and the buttons on it.

antilia-split-divider = Drag, or use the arrow keys, to resize the panes
antilia-split-collapse-left = Hide the left pane
antilia-split-collapse-right = Hide the right pane
antilia-split-collapse-top = Hide the top pane
antilia-split-collapse-bottom = Hide the bottom pane
antilia-split-restore = Show both panes

## The resizable elements (#417): the handle.

antilia-resizable-handle = Drag, or use the arrow keys, to resize

## The throttle (#419): a session's slowdown, and the button that opens it.

antilia-throttle-delay = Ajax delay
antilia-throttle-upload = Upload speed
antilia-throttle-hint = For this session only, the server waits before each Ajax request and reads the files sent at the speed chosen: the page as on a slow network.
antilia-throttle-timerless = The server has no timer: nothing slows down.
antilia-throttle-delay-none = None
antilia-throttle-delay-half-second = 0.5 s
antilia-throttle-delay-second = 1 s
antilia-throttle-delay-two-seconds = 2 s
antilia-throttle-delay-five-seconds = 5 s
antilia-throttle-upload-full = Full speed
antilia-throttle-upload-megabyte = 1 MB/s
antilia-throttle-upload-quarter-megabyte = 256 kB/s
antilia-throttle-upload-slow = 64 kB/s
antilia-throttle-button = Slow down Ajax and uploads
antilia-throttle-title = Slow down
antilia-throttle-state-delay = Ajax +{ $delay }
antilia-throttle-state-upload = Uploads { $speed }

## The desktop (#418): its taskbar, its windows' buttons, its menus and its dialogs.

antilia-desktop-taskbar = Windows
antilia-desktop-move = Move the taskbar: drag it, or press an arrow key
antilia-desktop-menu = All windows
antilia-desktop-new-window = Open a window
antilia-desktop-panes = Panes
antilia-desktop-default-pane = Main
antilia-desktop-new-pane = New pane
antilia-desktop-new-pane-name = Pane { $number }
antilia-desktop-rename-pane = Rename the pane
antilia-desktop-rename-pane-title = Rename { $pane }
antilia-desktop-remove-pane = Remove the pane
antilia-desktop-pane-name = Name
antilia-desktop-move-to-pane = Move to another pane
antilia-desktop-move-to-new-pane = New pane…
antilia-desktop-minimize = Minimize
antilia-desktop-maximize = Maximize
antilia-desktop-restore = Restore
antilia-desktop-close = Close
antilia-desktop-grid = Tile the windows
antilia-desktop-columns = Windows side by side
antilia-desktop-rows = Windows one above the other
antilia-desktop-cascade = Cascade the windows
antilia-desktop-expand = Fill the page
antilia-desktop-collapse = Back into the page
antilia-desktop-open-windows = Open
antilia-desktop-closed-windows = Closed
antilia-desktop-close-modified-title = Close { $window }?
antilia-desktop-close-modified = The changes in { $window } are not saved. Close the window and lose them?
antilia-desktop-discard = Close and lose them
antilia-desktop-keep = Keep it open
antilia-desktop-ok = OK
antilia-desktop-cancel = Cancel

## The menu (#113).

# The accessible name of the menu bar, which a page names its own way for one menu.
antilia-menu-label = Menu

## The wizard (#65).

# Its buttons: the step before, the step after, and the end, on the last step.
antilia-wizard-previous = Previous
antilia-wizard-next = Next
antilia-wizard-finish = Finish
antilia-wizard-cancel = Cancel
antilia-wizard-first = First
antilia-wizard-last = Last
antilia-wizard-steps = Steps

## The CRUD panel (#155).

# The search of the toolbar, its field's label for screen readers and its button, and the button of a new record.
antilia-crud-search-label = Search
antilia-crud-search = Search
antilia-crud-filters = { $count ->
    [0] Filters
   *[other] Filters ({ $count })
}
antilia-crud-filter = Filter
antilia-crud-filter-clear = Clear
antilia-crud-filter-from = From
antilia-crud-filter-to = To
antilia-crud-filter-any = Any
antilia-crud-filter-yes = Yes
antilia-crud-filter-no = No
antilia-crud-saved-view-name = Name of the view
antilia-crud-saved-view-shared = Shared with others
antilia-crud-saved-view-save = Save view
antilia-crud-saved-view-saved = The view “{ $view }” was saved.
antilia-crud-saved-view-not-saved = The view was not saved: sign in, give it a name, or delete one of your views first.
antilia-crud-saved-view-deleted = The view “{ $view }” was deleted.
antilia-crud-saved-view-gone = This view is no longer there.
antilia-crud-saved-view-shared-mark = shared
antilia-crud-saved-view-delete = Delete
antilia-crud-facets = Narrow down
antilia-crud-facets-apply = Apply
antilia-crud-facets-more = More
antilia-crud-facets-less = Fewer
antilia-crud-facets-clear = Clear all
antilia-crud-facets-remove = Remove
antilia-crud-facets-search = Search the values
antilia-crud-facets-pick = Choose…
antilia-crud-pick-confirm = Choose
antilia-crud-new = New
# The column of the rows' actions, and the actions.
antilia-crud-actions = Actions
antilia-crud-edit = Edit
antilia-crud-delete = Delete
# The dialog that creates or edits a record, and its buttons.
antilia-crud-new-title = New record
antilia-crud-edit-title = Edit record
antilia-crud-edit-title-record = Edit { $record }
antilia-crud-save = Save
antilia-crud-cancel = Cancel
# The dialog that asks before deleting a record; `-record` when the application names it.
antilia-crud-delete-title = Delete record
antilia-crud-delete-question = Delete this record? This cannot be undone.
antilia-crud-delete-question-record = Delete “{ $record }”? This cannot be undone.
# What the panel did.
antilia-crud-added = The record was added.
antilia-crud-added-record = “{ $record }” was added.
antilia-crud-saved = The record was saved.
antilia-crud-saved-record = “{ $record }” was saved.
antilia-crud-deleted = The record was deleted.
antilia-crud-deleted-record = “{ $record }” was deleted.
# A record changed by someone else since it was read is neither saved nor deleted.
antilia-crud-changed = Someone else changed this record since you opened it, so it was not saved. Close it and open it again to see their changes.
antilia-crud-delete-changed = Someone else changed this record since you asked to delete it, so it was not deleted.
antilia-crud-taken = Another record already has this key, so it was not added.
antilia-crud-refused = The database refused this record, so it was not saved. Check its values and try again.
# What the database refused, by the kind of constraint: at the fields it is about, or above the form.
antilia-crud-refused-unique = Another record already has a value that has to be unique, so this record was not saved.
antilia-crud-refused-reference = The record this one refers to is not there, so it was not saved. Choose another one.
antilia-crud-refused-check = The database does not accept this value, so the record was not saved. Check it and try again.
antilia-crud-refused-required = A value the database needs is missing, so the record was not saved.
antilia-crud-delete-refused = The database refused to delete this record, so it was not deleted. Other records may still refer to it.
# A row that is no longer in the list: deleted since, or a key the list did not show.
antilia-crud-gone = This record is no longer in the list. The list was loaded again.

## The themes (#223), Advanced Widgets' ThemeChoice.

# The label of the choice, and the label of each theme: the browser's light or dark one, then Advanced Widgets'.
antilia-theme-choice = Theme
antilia-theme-browser = Automatic (light or dark)
antilia-theme-default = Default (orange)
antilia-theme-blue = Blue
antilia-theme-red = Red
antilia-theme-grey = Grey
antilia-theme-green = Green
antilia-theme-navy = Navy blue
antilia-theme-light-blue = Light blue
antilia-theme-magenta = Magenta
antilia-theme-rose = Rose
antilia-theme-dark = Dark
antilia-theme-bootstrap = Bootstrap
antilia-theme-bootstrap-dark = Bootstrap (dark)

## The looks (#223), Advanced Widgets' LookChoice.

# The label of the choice, and the label of each look: the widgets' own, then those of a framework of CSS.
antilia-look-choice = Look
antilia-look-antilia = Antilia
antilia-look-bootstrap = Bootstrap
antilia-look-daisyui = daisyUI

## The theme editor (#231), Advanced Widgets' ThemeEditorPanel.

# The settings: the theme it starts from, light or dark, and the theme's name and class.
antilia-theme-editor-start = Start from
antilia-theme-editor-again = Start again
antilia-theme-editor-scheme = Colors
antilia-theme-editor-light = Light
antilia-theme-editor-dark = Dark
antilia-theme-editor-name = Name
antilia-theme-editor-class = Class name
antilia-theme-editor-apply = Apply
# What screen readers read for the picker of a property, such as --antilia-theme-primary.
antilia-theme-editor-pick = Pick the color of { $property }
# The export.
antilia-theme-editor-css = Your theme’s style sheet
antilia-theme-editor-rust = Your theme in Rust
antilia-theme-editor-download-css = Download the CSS
antilia-theme-editor-download-rust = Download the Rust
antilia-theme-editor-copy-css = Copy the CSS
antilia-theme-editor-copy-rust = Copy the Rust
antilia-theme-editor-yours = Your theme:
antilia-theme-editor-copy = Copy to the clipboard
# A text and its background whose contrast is below what WCAG 2 asks for, as 2.84 and 4.5.
antilia-theme-editor-contrast = { $foreground } on { $background } has a contrast of { $ratio }:1, below the { $needed }:1 WCAG asks for.
antilia-theme-editor-contrast-fine = Every text has the contrast WCAG asks for.
# Why a value is refused.
antilia-theme-editor-empty = Write a value.
antilia-theme-editor-too-long = The value is too long.
antilia-theme-editor-not-a-color = This is not a color: write #rrggbb, rgb(…), hsl(…) or transparent.
antilia-theme-editor-out-of-range = A number is out of its range.
antilia-theme-editor-not-a-shadow = This is not a shadow: write lengths and a color, such as 0 1px 3px rgba(0, 0, 0, 0.2), or none.
antilia-theme-editor-refused = Use only lowercase letters, digits and hyphens.
antilia-theme-editor-taken = A theme of Advanced Widgets has this already.
# What each property colors.
antilia-theme-editor-property-primary = headers, the bar of a progress bar
antilia-theme-editor-property-primary-dark = borders and gradients next to the primary color
antilia-theme-editor-property-on-primary = text on the primary color
antilia-theme-editor-property-accent = links, focus and drag indicators
antilia-theme-editor-property-text = text
antilia-theme-editor-property-surface = background of content, such as rows
antilia-theme-editor-property-surface-alt = alternating background, such as every other row
antilia-theme-editor-property-hover = background of the content under the pointer
antilia-theme-editor-property-selected = background of selected content
antilia-theme-editor-property-highlight = background of notices
antilia-theme-editor-property-toolbar = background of toolbars
antilia-theme-editor-property-border = borders
antilia-theme-editor-property-progress = the filled part of a progress bar
antilia-theme-editor-property-progress-dark = the gradient end of the filled part
antilia-theme-editor-property-track = the empty part of a progress bar
antilia-theme-editor-property-veil = the dimming over content blocked by a veil or a dialog
antilia-theme-editor-property-color-scheme = the color scheme of form controls
antilia-theme-editor-property-success = the color of what went well, such as a notification of success
antilia-theme-editor-property-error = the color of what went wrong, such as a notification of error
antilia-theme-editor-property-warning = the color of what asks for attention, such as a warning
antilia-theme-editor-property-info = the color of information, such as a notification of information
antilia-theme-editor-property-page = the page’s background, around the content
antilia-theme-editor-property-nav = the background of navigation, such as a side bar
antilia-theme-editor-property-primary-soft = a soft tint of the primary color, behind the current item of a menu
antilia-theme-editor-property-primary-text = the primary color as text, such as the current item of a menu or the text of a chip
antilia-theme-editor-property-muted = secondary text, such as hints and labels
antilia-theme-editor-property-accent-hover = links under the pointer
antilia-theme-editor-property-shadow = the shadow of raised content, such as cards
antilia-theme-editor-property-focus = the ring around a focused control

## The code editor (#421): its handle, and CodeMirror's phrases.

antilia-code-editor-resize = Drag, or use the arrow keys, to resize the editor
antilia-code-editor-find = Find
antilia-code-editor-replace = Replace
antilia-code-editor-next = next
antilia-code-editor-previous = previous
antilia-code-editor-all = all
antilia-code-editor-match-case = match case
antilia-code-editor-regexp = regexp
antilia-code-editor-by-word = by word
antilia-code-editor-replace-one = replace
antilia-code-editor-replace-all = replace all
antilia-code-editor-close = close
antilia-code-editor-current-match = current match
antilia-code-editor-on-line = on line
antilia-code-editor-replaced-matches = replaced $ matches
antilia-code-editor-replaced-match = replaced match on line $
antilia-code-editor-go-to-line = Go to line
antilia-code-editor-go = go
antilia-code-editor-control-character = Control character
antilia-code-editor-selection-deleted = Selection deleted
antilia-code-editor-folded-code = folded code
antilia-code-editor-unfold = unfold
antilia-code-editor-fold-line = Fold line
antilia-code-editor-unfold-line = Unfold line
antilia-code-editor-folded-lines = Folded lines
antilia-code-editor-unfolded-lines = Unfolded lines
antilia-code-editor-to = to
antilia-code-editor-diagnostics = Diagnostics
antilia-code-editor-no-diagnostics = No diagnostics
antilia-code-editor-errors = Errors in the text
antilia-json-end = Line { $line }, column { $column }: the JSON ends too early.
antilia-json-value = Line { $line }, column { $column }: a value was expected, not { $found }.
antilia-json-name = Line { $line }, column { $column }: a name in double quotes was expected, not { $found }.
antilia-json-colon = Line { $line }, column { $column }: ':' was expected, not { $found }.
antilia-json-object-next = Line { $line }, column { $column }: ',' or '{"}"}' was expected, not { $found }.
antilia-json-array-next = Line { $line }, column { $column }: ',' or ']' was expected, not { $found }.
antilia-json-trailing = Line { $line }, column { $column }: nothing should follow the value, but { $found } does.
antilia-json-string = Line { $line }, column { $column }: { $found } is not allowed here in a string.
antilia-json-number = Line { $line }, column { $column }: the number is not valid at { $found }.
antilia-markdown-preview-label = Preview
antilia-markdown-preview-placeholder = Nothing to preview

## The rich text editor (#422): its toolbars, their menus and forms, its count and its errors.

# The names of the tools, which their titles show and screen readers read.
antilia-rich-text-editor-tool-heading = Text style
antilia-rich-text-editor-tool-bold = Bold
antilia-rich-text-editor-tool-italic = Italic
antilia-rich-text-editor-tool-underline = Underline
antilia-rich-text-editor-tool-strike = Strikethrough
antilia-rich-text-editor-tool-code = Code
antilia-rich-text-editor-tool-superscript = Superscript
antilia-rich-text-editor-tool-subscript = Subscript
antilia-rich-text-editor-tool-text-color = Text color
antilia-rich-text-editor-tool-text-background = Background color
antilia-rich-text-editor-tool-link = Link
antilia-rich-text-editor-tool-bullet-list = Bulleted list
antilia-rich-text-editor-tool-ordered-list = Numbered list
antilia-rich-text-editor-tool-task-list = Task list
antilia-rich-text-editor-tool-blockquote = Quote
antilia-rich-text-editor-tool-code-block = Code block
antilia-rich-text-editor-tool-horizontal-rule = Horizontal line
antilia-rich-text-editor-tool-table = Table
antilia-rich-text-editor-tool-image = Image
antilia-rich-text-editor-tool-align-left = Align left
antilia-rich-text-editor-tool-align-center = Center
antilia-rich-text-editor-tool-align-right = Align right
antilia-rich-text-editor-tool-align-justify = Justify
antilia-rich-text-editor-tool-clear-formatting = Clear formatting
antilia-rich-text-editor-tool-undo = Undo
antilia-rich-text-editor-tool-redo = Redo
# The menu of the text style.
antilia-rich-text-editor-paragraph = Paragraph
antilia-rich-text-editor-plain-code = Plain text
antilia-rich-text-editor-heading = Heading { $level }
# The menus of the colors.
antilia-rich-text-editor-default-color = Default
antilia-rich-text-editor-no-background = None
antilia-rich-text-editor-recent-colors = Recent
antilia-rich-text-editor-color-gray = Gray
antilia-rich-text-editor-color-brown = Brown
antilia-rich-text-editor-color-red = Red
antilia-rich-text-editor-color-orange = Orange
antilia-rich-text-editor-color-yellow = Yellow
antilia-rich-text-editor-color-lime = Lime
antilia-rich-text-editor-color-green = Green
antilia-rich-text-editor-color-teal = Teal
antilia-rich-text-editor-color-cyan = Cyan
antilia-rich-text-editor-color-blue = Blue
antilia-rich-text-editor-color-indigo = Indigo
antilia-rich-text-editor-color-purple = Purple
antilia-rich-text-editor-color-pink = Pink
# The menu of the table.
antilia-rich-text-editor-table-insert = Insert table
antilia-rich-text-editor-table-row-before = Insert row above
antilia-rich-text-editor-table-row-after = Insert row below
antilia-rich-text-editor-table-row-delete = Delete row
antilia-rich-text-editor-table-column-before = Insert column before
antilia-rich-text-editor-table-column-after = Insert column after
antilia-rich-text-editor-table-column-delete = Delete column
antilia-rich-text-editor-table-header-row = Header row
antilia-rich-text-editor-table-delete = Delete table
# The forms of a link and of an image.
antilia-rich-text-editor-link-address = Address
antilia-rich-text-editor-link-new-tab = Open in a new tab
antilia-rich-text-editor-link-invalid = Links go to web or mail addresses only.
antilia-rich-text-editor-link-remove = Remove link
antilia-rich-text-editor-image-address = Image address
antilia-rich-text-editor-image-text = Text for screen readers
antilia-rich-text-editor-image-invalid = This image address is not allowed.
antilia-rich-text-editor-image-remove = Remove image
antilia-rich-text-editor-apply = Apply
antilia-rich-text-editor-cancel = Cancel
# The names of the toolbar and of the menu over a selection.
antilia-rich-text-editor-toolbar = Formatting
antilia-rich-text-editor-bubble = Formatting of the selection
# The count below the text, its numbers filled in by the browser.
antilia-rich-text-editor-characters = { $count } characters
antilia-rich-text-editor-character = { $count } character
antilia-rich-text-editor-characters-of-limit = { $count } of { $limit } characters
antilia-rich-text-editor-words = { $count } words
antilia-rich-text-editor-word = { $count } word
# The name of the checkbox of a task, its text filled in by the browser.
antilia-rich-text-editor-task = Task: { $task }
antilia-rich-text-editor-paste-lost = Part of the paste was left out: { $lost }.
antilia-rich-text-editor-paste-scripts = scripts
antilia-rich-text-editor-paste-embedded = embedded content
antilia-rich-text-editor-paste-forms = form fields
antilia-rich-text-editor-paste-images = images
antilia-rich-text-editor-paste-tables = tables
antilia-rich-text-editor-paste-links = links
antilia-rich-text-editor-paste-formatting = formatting
antilia-rich-text-editor-resize = Drag, or use the arrow keys, to resize the editor
# A text refused, naming what the cleaning would take away.
antilia-rich-text-editor-rejected = The text holds what the editor does not take: { $names }

# The uploads of the rich text editor (#422).
antilia-rich-text-editor-tool-images = Images in the text
antilia-rich-text-editor-tool-stored-image = Insert image from store
antilia-rich-text-editor-tool-attachment = Attach a file
antilia-rich-text-editor-tool-attachments = Files of the text
antilia-rich-text-editor-upload-images = Upload images…
antilia-rich-text-editor-upload-images-title = Upload images
antilia-rich-text-editor-drop-images = Drop images here
antilia-rich-text-editor-choose-images = Choose images…
antilia-rich-text-editor-attach-files = Attach files…
antilia-rich-text-editor-attach-files-title = Attach files
antilia-rich-text-editor-drop-files = Drop files here
antilia-rich-text-editor-choose-files = Choose files…
antilia-rich-text-editor-insert = Insert
antilia-rich-text-editor-close = Close
antilia-rich-text-editor-upload = Upload
antilia-rich-text-editor-scale-title = Images too large
antilia-rich-text-editor-scale-text = These images are larger than { $most } pixels. Tick those to scale down; the others are left out.
antilia-rich-text-editor-find-images = Name of the image
antilia-rich-text-editor-uploading = Uploading { $name }…
antilia-rich-text-editor-attaching = Attaching { $name }…
antilia-rich-text-editor-cancel-upload = Cancel the upload of { $name }
antilia-rich-text-editor-upload-done = Uploaded
antilia-rich-text-editor-upload-failed = { $name } could not be uploaded.
antilia-rich-text-editor-upload-too-large = { $name } is larger than { $size }.
antilia-rich-text-editor-upload-type = { $name } is not an image of a type the editor takes: { $types }.
antilia-rich-text-editor-upload-unscanned = { $name } could not be checked, so the editor does not take it.
antilia-rich-text-editor-upload-too-many = { $count } images at most at a time: { $left } left out.
antilia-rich-text-editor-upload-too-big = { $name } is { $size } pixels, larger than { $most }.
antilia-rich-text-editor-attachment-type = { $name } is not a file of a type the editor takes: { $types }.
antilia-rich-text-editor-attach-too-many = { $count } files at most at a time: { $left } left out.
antilia-rich-text-editor-remove-file = Remove { $name }
antilia-rich-text-editor-delete-file = Delete { $name }
antilia-rich-text-editor-no-images = The text has no images.
antilia-rich-text-editor-no-attachments = The text has no files.
antilia-rich-text-editor-the-image = The image
antilia-rich-text-editor-the-file = The file
antilia-rich-text-editor-finding-images = Searching…
antilia-rich-text-editor-no-stored-images = No stored images found.
antilia-rich-text-editor-scale-down = Scale { $name } down to { $size }
antilia-rich-text-editor-store-permanently = Store permanently
antilia-rich-text-editor-issue-spelling = Spelling
antilia-rich-text-editor-issue-grammar = Grammar
antilia-rich-text-editor-issue-style = Style
antilia-rich-text-editor-issue-replacements = Replacements
antilia-rich-text-editor-issue-replace = Replace with { $text }
antilia-rich-text-editor-issue-delete = Delete
antilia-rich-text-editor-issue-none = No suggestion
antilia-rich-text-editor-issue-ignore = Ignore
antilia-rich-text-editor-issue-close = Close
antilia-rich-text-editor-suggestions = Suggestions
antilia-rich-text-editor-suggestions-none = Nothing found
antilia-rich-text-editor-suggestions-finding = Searching…
antilia-rich-text-editor-proofread-failed = The text could not be checked.
antilia-rich-text-editor-suggest-failed = Nothing could be found.
antilia-rich-text-editor-permanent-failed = { $name } could not be stored permanently.
antilia-chart-empty = No records to draw.
antilia-chart-others = Others
antilia-qr-code = QR code
antilia-event-calendar-previous = Previous
antilia-event-calendar-next = Next
antilia-event-calendar-today = Today
antilia-event-calendar-month = Month
antilia-event-calendar-week = Week
antilia-event-calendar-day = Day
antilia-event-calendar-all-day = All day
antilia-event-calendar-more = { $count } more
antilia-crud-view-table = Table
antilia-crud-view-chart = Chart
antilia-crud-chart-by = Group by
antilia-crud-chart-by-month = { $column } by month
antilia-crud-chart-by-year = { $column } by year
antilia-crud-chart-measure = Show
antilia-crud-chart-count = Count
antilia-crud-chart-sum = Sum of { $column }
antilia-crud-chart-average = Average of { $column }
antilia-crud-chart-show = Draw
antilia-crud-chart-more = The { $groups } largest groups; the others are left out.
antilia-crud-view-groups = Groups
antilia-crud-groups-show = Show
antilia-crud-groups-rows =
    { $count ->
        [one] One row
       *[other] { $count } rows
    }
antilia-crud-groups-empty = No records to group.
antilia-question-confirm = Confirm
antilia-question-cancel = Cancel
