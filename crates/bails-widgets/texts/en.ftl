### The texts of the widgets of Advanced Widgets in English, which an application adds to its own with
### `Texts::builder().widget_texts(&["en"])`. Each key starts with `antilia-` and the widget's name. They are worded
### as Advanced Widgets words them, and as Wicket does those Advanced Widgets takes from it.

## The data table (#62).

# The rows shown, among those the filter keeps: Wicket's NavigatorLabel.
antilia-table-rows = Showing { $from } to { $to } of { $of }
# Wicket's datatable.no-records-found.
antilia-table-no-rows = No Records Found
# The buttons of the pages: Wicket's PagingNavigator.
antilia-table-first = Go to first page
antilia-table-previous = Go to previous page
antilia-table-next = Go to next page
antilia-table-last = Go to last page
antilia-table-select-row = Select row
antilia-table-select-page = Select all rows on this page

## The drop-down (#64).

# The text while nothing is chosen, the placeholder of the filter, and the text when it matches nothing.
antilia-dropdown-placeholder = Choose…
antilia-dropdown-filter = Filter…
antilia-dropdown-no-match = No matches
# The chip of the chosen options a button has no room for, and the label of the x of a chip.
antilia-dropdown-more = +{ $count } more
antilia-dropdown-remove = Remove { $choice }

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

## The auto-complete and the chips (#64).

# The text of the empty field, the text when nothing matches, the text while it searches, and the label of the x of a chip.
antilia-autocomplete-placeholder = Type to search…
antilia-autocomplete-no-match = No matches
antilia-autocomplete-searching = Searching…
antilia-autocomplete-remove = Remove { $choice }

## The dialog (#63).

# The title of the button closing a dialog, unless its template gives one: Advanced Widgets' Modal.close.
antilia-dialog-close = Close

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
