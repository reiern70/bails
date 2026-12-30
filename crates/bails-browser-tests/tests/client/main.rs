//! The JavaScript client in a real browser (#16): the request queue, morphing that keeps the focus and what the user
//! typed, the veil, the guard against double submits, expired state, the protocol's fixtures, the scripts and style
//! sheets components bring (#60), the events scripts fire (#62), the calls kept for the next page the browser shows
//! (#63), the examples, and the widgets of Advanced Widgets (#61): the copy buttons, the data table (#62), the dialog
//! and the notifications (#63), the inputs (#64), the tabs and the wizard (#65), the resumable uploader (#66), the menu
//! (#113), and the looks, which paint the pages under them (#99) and which an Ajax answer changes under started widgets
//! (#104), what the server pushes to the pages (#13), over server-sent events or WebSockets (#14), Bails' own data
//! table, rendered on the server (#32), the pages without the client, whose links and forms the browser sends itself
//! (#131), a form inside a form, with the client and without it (#142), and the listeners of Ajax calls and answers:
//! the application's, the page's scripts' and its elements' (#152), a handler that panics (#156), the CRUD panel
//! (#155), with the client, with the widgets' scripts blocked, and without JavaScript, the downloads a handler orders,
//! in each of their modes and without the client (#179), the Content Security Policy every page runs under, which the
//! browser fails a test for breaking (#183), the attributes of an element's Ajax calls: a debounce, a channel, a child
//! selector, parameters and an indicator, timers, and a form that checks its input as the user types (#186), with
//! groups of radio buttons and check boxes (#211), what the browser tells of itself, and the calls an answer makes
//! before its updates (#186), the looks of a framework of CSS, whose style sheet the page loads only while its look
//! needs it (#223), bundles (#182), the notifications, the drop-downs, the auto-completes, the chips, the date
//! pickers, the copy buttons and the upload fields rendered on the server (#229), the intercepts that send a visitor
//! to sign in and back to where they were going (#270), and the access rule that does it, and hides what a right taken
//! away showed (#160), the links that write their event's URL once, in their `href` (#140), applications under base
//! paths, two on one host (#199), the handlers that send the browser to another site the application allows (#372),
//! the size of a form's input: what a field's `maxlength` stops, and what a refused form keeps of longer input
//! (#379), the tree grid's keys, toggles, selection and widths of its columns (#416), the page of a session that
//! ended on its own (#577), and what morphing keeps of the page, what it resets and where it falls short (#840).
//!
//! Each test needs Chrome or Chromium, so the plain `cargo test` leaves them out; run them with
//! `cargo test -p bails-browser-tests -- --ignored`.

mod arranged_columns;
mod attributes;
mod authorization;
mod autocomplete;
mod base_path;
mod board;
mod bundles;
mod button;
mod calls;
mod check_group;
mod chips;
mod client_info;
mod clipboard;
mod collapsible;
mod configure;
mod control_focus;
mod crud_panel;
mod csp;
mod data_table;
mod data_view;
mod date_picker;
mod debug;
mod default_button;
mod desktop;
mod dialog;
mod download_button;
mod downloads;
mod drag;
mod drawing;
mod dropdown;
mod duplicate_tabs;
mod editable_label;
mod editor_handles;
mod editor_languages;
mod editor_own;
mod editor_palette;
mod editor_refused;
mod editor_restored;
mod editor_scroll;
mod editor_sends;
mod editor_tables;
mod editor_tools;
mod editor_trusted;
mod editor_writing;
mod event_calendar;
mod examples;
mod expired;
mod file_fields;
mod fire;
mod fixtures;
mod framework_looks;
mod head;
mod infinite_list;
mod init_redirect;
mod input_size;
mod inputs;
mod intercept;
mod lazy;
mod links;
mod listeners;
mod live_reload;
mod long_state;
mod look_ajax;
mod look_around;
mod looks;
mod markdown_preview;
#[path = "../../../antilia-widgets/tests/markup_contract/mod.rs"]
mod markup_contract;
mod menu;
mod morph;
mod morphing;
mod named_events;
mod nested;
mod no_client;
mod notifications;
mod page_loading_veil;
mod page_provider;
mod page_submit;
mod palette;
mod panics;
mod popover;
mod popup;
mod progress_bar;
mod push;
mod question;
mod queue;
mod redirect_to_site;
mod renders;
mod resizable;
mod row_ids;
mod scrollbar;
mod session_end;
mod showcase;
mod socket;
mod stateless_events;
mod stateless_resources;
mod submit;
mod suspend_calls;
mod table;
mod tabs;
mod theme_editor;
mod throttle;
mod time_field;
mod timers;
mod tree;
mod tree_grid;
mod uploads;
mod url_fragments;
mod validating;
mod veil;
mod veils;
mod widgets;
mod wizard;
