// The themes and looks of Advanced Widgets, as `widgets/scripts/assets.mjs` wrote them from `looks.json` in
// `dist/bails` of `widgets/vendor/antilia-core-v11.0.0-RC30.tgz`.
// Do not edit: run `node widgets/scripts/assets.mjs`.

use bails::asset::Asset;

use crate::look::Part;

/// The themes of `themes.css`: each one's name, whose class is `antilia-theme-<name>`, and whether it is dark.
pub(crate) const THEMES: [(&str, bool); 12] = [
    ("default", false),
    ("blue", false),
    ("red", false),
    ("grey", false),
    ("green", false),
    ("navy", false),
    ("light-blue", false),
    ("magenta", false),
    ("rose", false),
    ("dark", true),
    ("bootstrap", false),
    ("bootstrap-dark", true),
];

/// The attribute that names the look of an element and of what is inside it, which the widgets' scripts read.
pub(crate) const LOOK_ATTRIBUTE: &str = "data-antilia-look";

/// The aspects of the parts, by which a look made of others takes each part from one of them.
pub(crate) const ASPECTS: [&str; 4] = ["base", "color", "size", "state"];

/// The parts of the widgets: each one's name and its aspect, by its place in [`ASPECTS`].
pub(crate) const PARTS: [(&str, u8); 449] = [
    ("button", 0),
    ("button-primary", 1),
    ("button-secondary", 1),
    ("button-ghost", 1),
    ("button-danger", 1),
    ("button-small", 2),
    ("button-medium", 2),
    ("button-large", 2),
    ("button-icon-only", 2),
    ("button-icon", 0),
    ("button-label", 0),
    ("button-bar", 0),
    ("dialog-theme", 0),
    ("dialog-overlay", 0),
    ("dialog", 0),
    ("dialog-small", 2),
    ("dialog-medium", 2),
    ("dialog-large", 2),
    ("dialog-content", 0),
    ("dialog-header", 0),
    ("dialog-title", 0),
    ("dialog-close", 0),
    ("dialog-body", 0),
    ("dialog-footer", 0),
    ("table-host", 0),
    ("table", 0),
    ("table-veil", 0),
    ("table-headers", 0),
    ("table-header", 0),
    ("table-header-ascending", 3),
    ("table-header-descending", 3),
    ("table-header-unsorted", 3),
    ("table-sort", 0),
    ("table-sort-title", 0),
    ("table-sort-arrows", 0),
    ("table-sort-ascending", 0),
    ("table-sort-descending", 0),
    ("table-filler", 0),
    ("table-footer", 0),
    ("table-selection", 0),
    ("table-select", 0),
    ("table-select-page", 0),
    ("table-check", 0),
    ("table-body", 0),
    ("table-body-row", 0),
    ("table-body-cell", 0),
    ("table-rows", 0),
    ("table-row-odd", 0),
    ("table-row-even", 0),
    ("table-row-selected", 3),
    ("table-navigation-row", 0),
    ("table-navigation", 0),
    ("table-navigation-prefix", 0),
    ("table-paging", 0),
    ("table-navigator-label", 0),
    ("table-navigator", 0),
    ("table-pages", 0),
    ("table-page", 0),
    ("table-page-link", 0),
    ("table-actions", 0),
    ("table-action", 0),
    ("table-icon-action", 0),
    ("table-export", 0),
    ("table-export-xlsx", 0),
    ("table-page-size", 0),
    ("table-selection-toolbar", 0),
    ("table-selection-count", 0),
    ("table-selection-clear", 0),
    ("table-column-chooser", 0),
    ("table-column-chooser-menu", 0),
    ("table-column-chooser-column", 0),
    ("table-column-chooser-tick", 0),
    ("table-button", 0),
    ("table-button-primary", 1),
    ("table-button-secondary", 1),
    ("table-overlay", 0),
    ("table-overlay-veil", 0),
    ("table-overlay-over-rows", 0),
    ("table-overlay-window", 0),
    ("table-overlay-buttons", 0),
    ("table-confirmation-question", 0),
    ("column-mover", 0),
    ("column-move-ghost", 0),
    ("column-drop-marker", 0),
    ("column-resizer", 0),
    ("column-resize-guide", 0),
    ("column-resize-band", 0),
    ("column-resize-label", 0),
    ("dropdown", 0),
    ("dropdown-toggle", 0),
    ("dropdown-value", 0),
    ("dropdown-placeholder", 3),
    ("dropdown-arrow", 0),
    ("dropdown-menu", 0),
    ("dropdown-filter", 0),
    ("dropdown-list", 0),
    ("dropdown-group", 0),
    ("dropdown-group-label", 0),
    ("dropdown-group-list", 0),
    ("dropdown-option", 0),
    ("dropdown-option-none", 0),
    ("dropdown-option-active", 3),
    ("dropdown-check", 0),
    ("dropdown-text", 0),
    ("dropdown-empty", 0),
    ("datepicker", 0),
    ("datepicker-field", 0),
    ("datepicker-text", 0),
    ("datepicker-toggle", 0),
    ("datepicker-icon", 0),
    ("datepicker-popup", 0),
    ("datepicker-header", 0),
    ("datepicker-previous", 0),
    ("datepicker-title", 0),
    ("datepicker-next", 0),
    ("datepicker-body", 0),
    ("datepicker-days", 0),
    ("datepicker-day", 0),
    ("datepicker-day-outside", 3),
    ("datepicker-months", 0),
    ("datepicker-month", 0),
    ("datepicker-years", 0),
    ("datepicker-year", 0),
    ("datepicker-clock", 0),
    ("datepicker-hour", 0),
    ("datepicker-minute", 0),
    ("datepicker-colon", 0),
    ("datepicker-period", 0),
    ("datepicker-footer", 0),
    ("datepicker-today", 0),
    ("datepicker-clear", 0),
    ("datepicker-close", 0),
    ("autocomplete", 0),
    ("autocomplete-field", 0),
    ("autocomplete-chips", 0),
    ("autocomplete-text", 0),
    ("autocomplete-menu", 0),
    ("autocomplete-list", 0),
    ("autocomplete-option", 0),
    ("autocomplete-option-active", 3),
    ("autocomplete-content", 0),
    ("autocomplete-actions", 0),
    ("autocomplete-action", 0),
    ("autocomplete-status", 0),
    ("autocomplete-tooltip", 0),
    ("chip", 0),
    ("chip-more", 0),
    ("chip-text", 0),
    ("chip-remove", 0),
    ("clipboard-host", 0),
    ("clipboard-copied", 0),
    ("clipboard-status", 0),
    ("list", 0),
    ("list-item", 0),
    ("list-status", 0),
    ("notifications", 0),
    ("notification-stack", 0),
    ("notification", 0),
    ("notification-success", 1),
    ("notification-info", 1),
    ("notification-warning", 1),
    ("notification-error", 1),
    ("notification-note", 1),
    ("notification-header", 0),
    ("notification-icon", 0),
    ("notification-title", 0),
    ("notification-close", 0),
    ("notification-body", 0),
    ("notification-countdown", 0),
    ("palette", 0),
    ("palette-side", 0),
    ("palette-available", 0),
    ("palette-selected", 0),
    ("palette-title", 0),
    ("palette-filter", 0),
    ("palette-list", 0),
    ("palette-item", 0),
    ("palette-item-active", 3),
    ("palette-number", 0),
    ("palette-text", 0),
    ("palette-match", 0),
    ("palette-empty", 0),
    ("palette-buttons", 0),
    ("palette-order", 0),
    ("palette-button", 0),
    ("palette-arrow", 0),
    ("palette-ghost", 0),
    ("palette-marker", 0),
    ("progress", 0),
    ("progress-value", 0),
    ("progress-label", 0),
    ("progress-still", 0),
    ("file-picker", 0),
    ("file-picker-choose", 0),
    ("file-picker-zone", 0),
    ("file-picker-zone-over", 3),
    ("file-picker-icon", 0),
    ("file-picker-prompt", 0),
    ("file-picker-summary", 0),
    ("file-picker-clear", 0),
    ("file-picker-files", 0),
    ("file-picker-file", 0),
    ("file-picker-name", 0),
    ("file-picker-size", 0),
    ("file-picker-remove", 0),
    ("file-picker-file-invalid", 3),
    ("file-picker-zone-invalid", 3),
    ("file-picker-error", 0),
    ("upload-progress", 0),
    ("upload-status", 0),
    ("upload-status-done", 3),
    ("upload-status-failed", 3),
    ("resumable-upload", 0),
    ("resumable-upload-toolbar", 0),
    ("resumable-upload-pause-all", 0),
    ("resumable-upload-resume-all", 0),
    ("resumable-upload-clear", 0),
    ("resumable-upload-list", 0),
    ("resumable-upload-item", 0),
    ("resumable-upload-item-done", 3),
    ("resumable-upload-item-failed", 3),
    ("resumable-upload-item-paused", 3),
    ("resumable-upload-head", 0),
    ("resumable-upload-name", 0),
    ("resumable-upload-size", 0),
    ("resumable-upload-actions", 0),
    ("resumable-upload-play", 0),
    ("resumable-upload-pause", 0),
    ("resumable-upload-stop", 0),
    ("resumable-upload-announcer", 0),
    ("resumable-upload-question", 0),
    ("resumable-upload-question-text", 0),
    ("resumable-upload-question-actions", 0),
    ("resumable-upload-question-resume", 0),
    ("resumable-upload-question-cancel", 0),
    ("collapsible-frame", 0),
    ("collapsible", 0),
    ("collapsible-title", 0),
    ("collapsible-body", 0),
    ("collapsible-actions", 0),
    ("floating-panel", 0),
    ("floating-panel-header", 0),
    ("floating-panel-title", 0),
    ("floating-panel-body", 0),
    ("floating-panel-close", 0),
    ("tabs", 0),
    ("tabs-tabs", 0),
    ("tabs-pills", 0),
    ("tabs-underline", 0),
    ("tab-row", 0),
    ("tab-row-tabs", 0),
    ("tab-row-pills", 0),
    ("tab-row-underline", 0),
    ("tabs-segmented", 0),
    ("tabs-folder", 0),
    ("tabs-lifted", 0),
    ("tabs-sidebar", 0),
    ("tabs-steps", 0),
    ("tabs-cards", 0),
    ("tabs-horizontal", 0),
    ("tabs-vertical", 0),
    ("tabs-list", 0),
    ("tabs-list-tabs", 0),
    ("tabs-list-pills", 0),
    ("tabs-list-underline", 0),
    ("tab", 0),
    ("tab-button", 0),
    ("tab-icon", 0),
    ("tab-title", 0),
    ("tab-actions", 0),
    ("tab-close", 0),
    ("tab-mark", 0),
    ("tab-modified", 3),
    ("tabs-panels", 0),
    ("tabs-panel", 0),
    ("tabs-confirm", 0),
    ("popover", 0),
    ("popover-default", 1),
    ("popover-info", 1),
    ("popover-success", 1),
    ("popover-warning", 1),
    ("popover-error", 1),
    ("popover-card", 0),
    ("popover-solid", 0),
    ("popover-outline", 0),
    ("popover-glass", 0),
    ("popover-inverse", 0),
    ("popover-callout", 0),
    ("popover-aurora", 0),
    ("popover-comic", 0),
    ("popover-neon", 0),
    ("popover-arrow", 0),
    ("popover-header", 0),
    ("popover-title", 0),
    ("popover-close", 0),
    ("popover-body", 0),
    ("popover-content", 0),
    ("menu", 0),
    ("menu-horizontal", 0),
    ("menu-vertical", 0),
    ("menu-inline", 0),
    ("menu-bar", 0),
    ("menu-pills", 0),
    ("menu-underline", 0),
    ("menu-sidebar", 0),
    ("menu-list", 0),
    ("menu-list-bar", 0),
    ("menu-list-pills", 0),
    ("menu-list-underline", 0),
    ("menu-list-sidebar", 0),
    ("menu-item", 0),
    ("menu-link", 0),
    ("menu-icon", 0),
    ("menu-label", 0),
    ("menu-submenu", 0),
    ("menu-submenu-item", 0),
    ("menu-submenu-link", 0),
    ("menu-separator", 0),
    ("menu-current", 3),
    ("menu-current-parent", 3),
    ("breadcrumb", 0),
    ("breadcrumb-chevron", 0),
    ("breadcrumb-slash", 0),
    ("breadcrumb-arrow", 0),
    ("breadcrumb-list", 0),
    ("breadcrumb-item", 0),
    ("breadcrumb-link", 0),
    ("breadcrumb-page", 0),
    ("breadcrumb-text", 0),
    ("breadcrumb-icon", 0),
    ("breadcrumb-label", 0),
    ("breadcrumb-more", 0),
    ("breadcrumb-more-button", 0),
    ("breadcrumb-current", 3),
    ("wizard", 0),
    ("wizard-header", 0),
    ("wizard-title", 0),
    ("wizard-title-hidden", 3),
    ("wizard-breadcrumb", 0),
    ("wizard-breadcrumb-in-title", 0),
    ("wizard-body", 0),
    ("wizard-buttons", 0),
    ("wizard-buttons-top", 0),
    ("wizard-buttons-bottom", 0),
    ("tree", 0),
    ("tree-json", 0),
    ("tree-grid", 0),
    ("tree-grid-grid", 0),
    ("tree-grid-row", 0),
    ("tree-grid-tree-cell", 0),
    ("tree-group", 0),
    ("tree-roots", 0),
    ("tree-item", 0),
    ("tree-item-leaf", 3),
    ("tree-item-selected", 3),
    ("tree-row", 0),
    ("tree-toggle", 0),
    ("tree-icon", 0),
    ("tree-content", 0),
    ("tree-status", 0),
    ("tree-node", 0),
    ("tree-node-leaf", 3),
    ("tree-node-selected", 3),
    ("tree-node-button", 0),
    ("tree-junction", 0),
    ("split", 0),
    ("split-pane", 0),
    ("split-first", 0),
    ("split-second", 0),
    ("split-divider", 0),
    ("split-collapse", 0),
    ("resizable", 0),
    ("resizable-handle", 0),
    ("code-editor", 0),
    ("code-editor-field", 0),
    ("markdown-preview", 0),
    ("markdown-preview-table", 0),
    ("rich-text-editor", 0),
    ("rich-text-editor-field", 0),
    ("rich-text-toolbar", 0),
    ("rich-text-bubble", 0),
    ("rich-text-group", 0),
    ("rich-text-tool", 0),
    ("rich-text-tool-active", 3),
    ("rich-text-menu", 0),
    ("rich-text-menu-item", 0),
    ("rich-text-menu-item-active", 3),
    ("rich-text-menu-separator", 0),
    ("rich-text-content", 0),
    ("rich-text-status", 0),
    ("rich-text-form", 0),
    ("rich-text-form-label", 0),
    ("rich-text-form-input", 0),
    ("rich-text-form-check", 0),
    ("rich-text-form-checkbox", 0),
    ("rich-text-form-error", 0),
    ("rich-text-form-buttons", 0),
    ("rich-text-view", 0),
    ("ck-editor", 0),
    ("ck-editor-field", 0),
    ("ck-editor-status", 0),
    ("ck-editor-view", 0),
    ("desktop", 0),
    ("desktop-area", 0),
    ("desktop-taskbar", 0),
    ("desktop-tasks", 0),
    ("desktop-task", 0),
    ("desktop-task-icon", 0),
    ("desktop-task-title", 0),
    ("desktop-tiling", 0),
    ("desktop-tile", 0),
    ("desktop-grip", 0),
    ("desktop-expand", 0),
    ("desktop-menu-button", 0),
    ("desktop-menu", 0),
    ("desktop-menu-group", 0),
    ("desktop-menu-group-heading", 0),
    ("desktop-menu-item", 0),
    ("desktop-launcher", 0),
    ("desktop-panes", 0),
    ("desktop-pane", 0),
    ("desktop-pane-action", 0),
    ("desktop-confirm", 0),
    ("desktop-prompt", 0),
    ("desktop-prompt-field", 0),
    ("desktop-prompt-input", 0),
    ("window", 0),
    ("window-header", 0),
    ("window-icon", 0),
    ("window-title", 0),
    ("window-body", 0),
    ("window-controls", 0),
    ("window-control", 0),
    ("window-handle", 0),
    ("scrollbar", 0),
    ("scrollbar-host", 0),
    ("scrollbar-track", 0),
    ("scrollbar-rail", 0),
    ("scrollbar-thumb", 0),
    ("theme-editor", 0),
    ("theme-editor-grid", 0),
    ("theme-editor-property", 0),
    ("theme-editor-property-text", 0),
    ("theme-editor-property-input", 0),
    ("theme-editor-field", 0),
    ("theme-editor-output", 0),
    ("theme-editor-class", 0),
    ("theme-editor-css", 0),
    ("theme-editor-copy", 0),
];

/// The looks: each one's name, the style sheet that bridges its framework to the widgets, and the classes it gives
/// each part of [`PARTS`], by its place there, `""` for none.
pub(crate) static LOOKS: [(&str, Option<&Asset>, [&str; 449]); 3] = [
    (
        "antilia",
        None,
        [
            "ant-button",
            "ant-button--primary",
            "ant-button--secondary",
            "ant-button--ghost",
            "ant-button--danger",
            "ant-button--small",
            "ant-button--medium",
            "ant-button--large",
            "ant-button--icon-only",
            "ant-button__icon",
            "ant-button__label",
            "ant-button-bar",
            "dialog-theme-default",
            "modal-dialog-overlay",
            "modal-dialog",
            "modal-dialog-small",
            "modal-dialog-medium",
            "modal-dialog-large",
            "modal-dialog-content",
            "modal-dialog-header",
            "modal-dialog-title",
            "modal-dialog-close",
            "modal-dialog-body",
            "modal-dialog-footer",
            "ant-data-table-host",
            "ant-data-table",
            "ant-data-table-veil",
            "ant-data-table-headers",
            "ant-data-table-header",
            "wicket_orderUp",
            "wicket_orderDown",
            "wicket_orderNone",
            "ant-data-table-sort",
            "ant-data-table-sort-title",
            "ant-data-table-sort-arrows",
            "ant-data-table-sort-asc",
            "ant-data-table-sort-desc",
            "ant-data-table-filler",
            "ant-data-table-footer",
            "ant-data-table-selection",
            "ant-data-table-select",
            "ant-data-table-select-page",
            "ant-data-table-check",
            "ant-data-table-body",
            "ant-data-table-body-row",
            "ant-data-table-body-cell",
            "ant-data-table-rows",
            "odd",
            "even",
            "selected",
            "navigation",
            "ant-data-table-navigation",
            "ant-data-table-navigation-prefix",
            "ant-data-table-paging",
            "navigatorLabel",
            "navigator",
            "",
            "goto",
            "",
            "ant-data-table-actions",
            "ant-data-table-action",
            "ant-data-table-icon-action",
            "ant-data-table-export-csv",
            "ant-data-table-export-xlsx",
            "ant-data-table-page-size",
            "ant-data-table-selection-toolbar",
            "ant-data-table-selection-count",
            "ant-data-table-selection-clear",
            "ant-data-table-column-chooser",
            "ant-data-table-column-chooser-menu",
            "ant-data-table-column-chooser-column",
            "ant-data-table-column-chooser-tick",
            "ant-data-table-button",
            "ant-data-table-button-primary",
            "",
            "ant-data-table-overlay",
            "ant-data-table-overlay-veil",
            "ant-data-table-overlay-body",
            "ant-data-table-overlay-window",
            "ant-data-table-overlay-buttons",
            "ant-data-table-confirmation-question",
            "antilia-col-mover",
            "antilia-col-move-ghost",
            "antilia-col-drop-marker",
            "antilia-col-resizer",
            "antilia-col-resize-guide",
            "antilia-col-resize-band",
            "antilia-col-resize-label",
            "antilia-dropdown",
            "antilia-dropdown-toggle",
            "antilia-dropdown-value",
            "antilia-dropdown-placeholder",
            "antilia-dropdown-arrow",
            "antilia-dropdown-menu",
            "antilia-dropdown-filter",
            "antilia-dropdown-list",
            "antilia-dropdown-group",
            "antilia-dropdown-group-label",
            "antilia-dropdown-group-list",
            "antilia-dropdown-option",
            "antilia-dropdown-option-none",
            "antilia-dropdown-active",
            "antilia-dropdown-check",
            "antilia-dropdown-text",
            "antilia-dropdown-empty",
            "antilia-datepicker",
            "antilia-datepicker-field",
            "antilia-datepicker-text",
            "antilia-datepicker-toggle",
            "antilia-datepicker-icon",
            "antilia-datepicker-popup",
            "antilia-datepicker-header",
            "antilia-datepicker-previous",
            "antilia-datepicker-title",
            "antilia-datepicker-next",
            "antilia-datepicker-body",
            "antilia-datepicker-days",
            "antilia-datepicker-day",
            "antilia-datepicker-outside",
            "antilia-datepicker-months",
            "antilia-datepicker-month",
            "antilia-datepicker-years",
            "antilia-datepicker-year",
            "antilia-datepicker-clock",
            "antilia-datepicker-hour",
            "antilia-datepicker-minute",
            "antilia-datepicker-colon",
            "antilia-datepicker-period",
            "antilia-datepicker-footer",
            "antilia-datepicker-today",
            "antilia-datepicker-clear",
            "antilia-datepicker-close",
            "antilia-autocomplete",
            "antilia-autocomplete-field",
            "antilia-autocomplete-chips",
            "antilia-autocomplete-text",
            "antilia-autocomplete-menu",
            "antilia-autocomplete-list",
            "antilia-autocomplete-option",
            "antilia-autocomplete-active",
            "antilia-autocomplete-content",
            "antilia-autocomplete-actions",
            "antilia-autocomplete-action",
            "antilia-autocomplete-status",
            "antilia-autocomplete-tooltip",
            "antilia-chip",
            "antilia-chip-more",
            "antilia-chip-text",
            "antilia-chip-remove",
            "antilia-clipboard-host",
            "antilia-clipboard-copied",
            "antilia-clipboard-status",
            "json-infinite-list",
            "json-infinite-list-item",
            "json-infinite-list-status",
            "antilia-notifications",
            "antilia-notifications-stack",
            "antilia-notification",
            "antilia-notification-success",
            "antilia-notification-info",
            "antilia-notification-warning",
            "antilia-notification-error",
            "antilia-notification-note",
            "antilia-notification-header",
            "antilia-notification-icon",
            "antilia-notification-title",
            "antilia-notification-close",
            "antilia-notification-body",
            "antilia-notification-countdown",
            "antilia-palette",
            "antilia-palette-side",
            "antilia-palette-available",
            "antilia-palette-selected",
            "antilia-palette-title",
            "antilia-palette-filter",
            "antilia-palette-list",
            "antilia-palette-item",
            "antilia-palette-active",
            "antilia-palette-number",
            "antilia-palette-text",
            "antilia-palette-match",
            "antilia-palette-empty",
            "antilia-palette-buttons",
            "antilia-palette-order",
            "antilia-palette-button",
            "antilia-palette-arrow",
            "antilia-palette-ghost",
            "antilia-palette-marker",
            "antilia-progress-bar",
            "antilia-progress-bar-value",
            "antilia-progress-bar-label",
            "antilia-progress-bar-still",
            "antilia-file-picker",
            "antilia-file-picker-choose",
            "antilia-file-picker-zone",
            "antilia-file-picker-zone-over",
            "antilia-file-picker-icon",
            "antilia-file-picker-prompt",
            "antilia-file-picker-summary",
            "antilia-file-picker-clear",
            "antilia-file-picker-files",
            "antilia-file-picker-file",
            "antilia-file-picker-name",
            "antilia-file-picker-size",
            "antilia-file-picker-remove",
            "antilia-file-picker-file-invalid",
            "antilia-file-picker-zone-invalid",
            "antilia-file-picker-error",
            "antilia-upload-progress",
            "antilia-upload-status",
            "antilia-upload-status-done",
            "antilia-upload-status-failed",
            "antilia-resumable-upload",
            "antilia-resumable-upload-toolbar",
            "antilia-resumable-upload-pause-all",
            "antilia-resumable-upload-resume-all",
            "antilia-resumable-upload-clear",
            "antilia-resumable-upload-list",
            "antilia-resumable-upload-item",
            "antilia-resumable-upload-item-done",
            "antilia-resumable-upload-item-failed",
            "antilia-resumable-upload-item-paused",
            "antilia-resumable-upload-head",
            "antilia-resumable-upload-name",
            "antilia-resumable-upload-size",
            "antilia-resumable-upload-actions",
            "antilia-resumable-upload-play",
            "antilia-resumable-upload-pause",
            "antilia-resumable-upload-stop",
            "antilia-resumable-upload-announcer",
            "antilia-resumable-upload-question",
            "antilia-resumable-upload-question-text",
            "antilia-resumable-upload-question-actions",
            "antilia-resumable-upload-question-resume",
            "antilia-resumable-upload-question-cancel",
            "antilia-collapsible-frame",
            "antilia-collapsible",
            "antilia-collapsible-title",
            "antilia-collapsible-body",
            "antilia-collapsible-actions",
            "antilia-floating-panel",
            "antilia-floating-panel-header",
            "antilia-floating-panel-title",
            "antilia-floating-panel-body",
            "antilia-floating-panel-close",
            "antilia-tabs",
            "antilia-tabs-tabs",
            "antilia-tabs-pills",
            "antilia-tabs-underline",
            "tab-row",
            "",
            "",
            "",
            "antilia-tabs-segmented",
            "antilia-tabs-folder",
            "antilia-tabs-lifted",
            "antilia-tabs-sidebar",
            "antilia-tabs-steps",
            "antilia-tabs-cards",
            "antilia-tabs-horizontal",
            "antilia-tabs-vertical",
            "antilia-tabs-list",
            "",
            "",
            "",
            "antilia-tab",
            "antilia-tab-button",
            "antilia-tab-icon",
            "antilia-tab-title",
            "antilia-tab-actions",
            "antilia-tab-close",
            "antilia-tab-mark",
            "antilia-tab-modified",
            "antilia-tabs-panels",
            "antilia-tabs-panel",
            "antilia-tabs-confirm",
            "antilia-popover",
            "antilia-popover-default",
            "antilia-popover-info",
            "antilia-popover-success",
            "antilia-popover-warning",
            "antilia-popover-error",
            "antilia-popover-card",
            "antilia-popover-solid",
            "antilia-popover-outline",
            "antilia-popover-glass",
            "antilia-popover-inverse",
            "antilia-popover-callout",
            "antilia-popover-aurora",
            "antilia-popover-comic",
            "antilia-popover-neon",
            "antilia-popover-arrow",
            "antilia-popover-header",
            "antilia-popover-title",
            "antilia-popover-close",
            "antilia-popover-body",
            "antilia-popover-content",
            "antilia-menu",
            "antilia-menu-horizontal",
            "antilia-menu-vertical",
            "antilia-menu-inline",
            "antilia-menu-bar",
            "antilia-menu-pills",
            "antilia-menu-underline",
            "antilia-menu-sidebar",
            "antilia-menu-list",
            "",
            "",
            "",
            "",
            "antilia-menu-item",
            "antilia-menu-link",
            "antilia-menu-icon",
            "antilia-menu-label",
            "antilia-menu-submenu",
            "antilia-menu-submenu-item",
            "antilia-menu-submenu-link",
            "antilia-menu-separator",
            "antilia-menu-current",
            "antilia-menu-current-parent",
            "antilia-breadcrumb",
            "antilia-breadcrumb-chevron",
            "antilia-breadcrumb-slash",
            "antilia-breadcrumb-arrow",
            "antilia-breadcrumb-list",
            "antilia-breadcrumb-item",
            "antilia-breadcrumb-link",
            "antilia-breadcrumb-page",
            "antilia-breadcrumb-text",
            "antilia-breadcrumb-icon",
            "antilia-breadcrumb-label",
            "antilia-breadcrumb-more",
            "antilia-breadcrumb-more-button",
            "antilia-breadcrumb-current",
            "antilia-wizard",
            "antilia-wizard-header",
            "antilia-wizard-title",
            "antilia-wizard-title-hidden",
            "antilia-wizard-breadcrumb",
            "antilia-wizard-breadcrumb-in-title",
            "antilia-wizard-body",
            "antilia-wizard-buttons",
            "antilia-wizard-buttons-top",
            "antilia-wizard-buttons-bottom",
            "antilia-tree",
            "json-tree",
            "antilia-tree-grid",
            "antilia-tree-grid-grid",
            "antilia-tree-grid-row",
            "antilia-tree-grid-tree-cell",
            "antilia-tree-group",
            "antilia-tree-roots",
            "antilia-tree-item",
            "antilia-tree-item--leaf",
            "antilia-tree-item--selected",
            "antilia-tree-row",
            "antilia-tree-toggle",
            "antilia-tree-icon",
            "antilia-tree-content",
            "antilia-tree-status",
            "antilia-tree-node",
            "antilia-tree-node--leaf",
            "antilia-tree-node--selected",
            "antilia-tree-node-button",
            "antilia-tree-junction",
            "antilia-split",
            "antilia-split-pane",
            "antilia-split-first",
            "antilia-split-second",
            "antilia-split-divider",
            "antilia-split-collapse",
            "antilia-resizable",
            "antilia-resizable-handle",
            "antilia-code-editor",
            "antilia-code-editor-field",
            "antilia-markdown-preview",
            "antilia-markdown-preview-table",
            "antilia-rich-text-editor",
            "antilia-rich-text-editor-field",
            "antilia-rich-text-toolbar",
            "antilia-rich-text-bubble",
            "antilia-rich-text-group",
            "antilia-rich-text-tool",
            "antilia-rich-text-tool-active",
            "antilia-rich-text-menu",
            "antilia-rich-text-menu-item",
            "antilia-rich-text-menu-item-active",
            "antilia-rich-text-menu-separator",
            "antilia-rich-text-content",
            "antilia-rich-text-status",
            "antilia-rich-text-form",
            "antilia-rich-text-form-label",
            "antilia-rich-text-form-input",
            "antilia-rich-text-form-check",
            "antilia-rich-text-form-checkbox",
            "antilia-rich-text-form-error",
            "antilia-rich-text-form-buttons",
            "antilia-rich-text-view",
            "antilia-ck-editor",
            "antilia-ck-editor-field",
            "antilia-ck-editor-status",
            "antilia-ck-editor-view ck-content",
            "antilia-desktop",
            "antilia-desktop-area",
            "antilia-desktop-taskbar",
            "antilia-desktop-tasks",
            "antilia-desktop-task",
            "antilia-desktop-task-icon",
            "antilia-desktop-task-title",
            "antilia-desktop-tiling",
            "antilia-desktop-tile",
            "antilia-desktop-grip",
            "antilia-desktop-expand",
            "antilia-desktop-menu-button",
            "antilia-desktop-menu",
            "antilia-desktop-menu-group",
            "antilia-desktop-menu-group-heading",
            "antilia-desktop-menu-item",
            "antilia-desktop-launcher",
            "antilia-desktop-panes",
            "antilia-desktop-pane",
            "antilia-desktop-pane-action",
            "antilia-desktop-confirm",
            "antilia-desktop-prompt",
            "antilia-desktop-prompt-field",
            "antilia-desktop-prompt-input",
            "antilia-window",
            "antilia-window-header",
            "antilia-window-icon",
            "antilia-window-title",
            "antilia-window-body",
            "antilia-window-controls",
            "antilia-window-control",
            "antilia-window-handle",
            "antilia-scrollbar",
            "antilia-scrollbar-host",
            "antilia-scrollbar-track",
            "antilia-scrollbar-rail",
            "antilia-scrollbar-thumb",
            "theme-editor-properties",
            "theme-editor-grid",
            "theme-editor-property",
            "theme-editor-property-text",
            "theme-editor-property-input",
            "",
            "theme-editor-output",
            "theme-editor-class",
            "theme-editor-css",
            "theme-editor-copy",
        ],
    ),
    (
        "bootstrap",
        Some(&crate::assets::LOOK_BOOTSTRAP_CSS),
        [
            "btn",
            "btn-primary",
            "btn-secondary",
            "btn-link",
            "btn-danger",
            "btn-sm",
            "",
            "btn-lg",
            "ant-button--icon-only",
            "",
            "",
            "btn-toolbar",
            "",
            "",
            "",
            "modal-sm",
            "",
            "modal-lg",
            "modal-content",
            "modal-header",
            "modal-title fs-5",
            "btn-close",
            "modal-body",
            "modal-footer",
            "",
            "table table-hover",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "table-group-divider fw-semibold",
            "",
            "form-check-input",
            "form-check-input",
            "form-check-input",
            "",
            "",
            "",
            "",
            "",
            "",
            "table-active",
            "",
            "",
            "",
            "",
            "text-body-secondary",
            "",
            "pagination pagination-sm",
            "page-item",
            "page-link",
            "",
            "btn btn-sm",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "dropdown",
            "dropdown-menu",
            "dropdown-item",
            "",
            "btn btn-sm",
            "btn-primary",
            "btn-secondary",
            "",
            "",
            "",
            "modal-content",
            "modal-footer",
            "",
            "",
            "shadow",
            "",
            "",
            "",
            "",
            "badge text-bg-dark",
            "",
            "form-select",
            "",
            "text-body-secondary",
            "",
            "dropdown-menu",
            "form-control",
            "",
            "",
            "dropdown-header",
            "",
            "dropdown-item",
            "",
            "",
            "",
            "",
            "dropdown-item-text",
            "",
            "input-group",
            "form-control",
            "btn btn-outline-secondary",
            "",
            "dropdown-menu",
            "",
            "btn btn-sm",
            "btn btn-sm",
            "btn btn-sm",
            "",
            "",
            "btn btn-sm",
            "text-body-tertiary",
            "",
            "btn btn-sm",
            "",
            "btn btn-sm",
            "",
            "form-control form-control-sm",
            "form-control form-control-sm",
            "",
            "btn btn-sm btn-outline-secondary",
            "",
            "btn btn-sm btn-link",
            "btn btn-sm btn-link",
            "btn btn-sm btn-link",
            "",
            "form-control",
            "",
            "",
            "dropdown-menu",
            "",
            "dropdown-item",
            "",
            "",
            "",
            "",
            "dropdown-item-text",
            "",
            "badge rounded-pill",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "text-body-secondary",
            "",
            "",
            "alert",
            "alert-success",
            "alert-info",
            "alert-warning",
            "alert-danger",
            "alert-secondary",
            "",
            "",
            "alert-heading",
            "btn-close",
            "",
            "",
            "",
            "card",
            "",
            "",
            "card-header",
            "form-control",
            "list-group list-group-flush",
            "list-group-item list-group-item-action",
            "active",
            "",
            "",
            "mark",
            "text-body-secondary",
            "",
            "",
            "btn btn-outline-secondary",
            "",
            "shadow",
            "",
            "progress",
            "",
            "",
            "",
            "",
            "",
            "card card-body",
            "border-primary",
            "",
            "",
            "form-text",
            "",
            "list-group list-group-flush",
            "list-group-item",
            "",
            "text-body-secondary",
            "",
            "list-group-item-danger",
            "border-danger",
            "invalid-feedback d-block",
            "",
            "form-text",
            "text-success",
            "text-danger",
            "",
            "",
            "",
            "",
            "",
            "list-group",
            "list-group-item",
            "border-success",
            "border-danger",
            "",
            "",
            "fw-semibold",
            "text-body-secondary",
            "",
            "",
            "",
            "",
            "visually-hidden",
            "alert alert-warning",
            "",
            "",
            "",
            "",
            "card",
            "",
            "card-header",
            "card-body",
            "",
            "card",
            "card-header",
            "",
            "card-body",
            "btn-close",
            "",
            "",
            "",
            "",
            "nav",
            "nav-tabs",
            "nav-pills",
            "nav-underline",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "nav nav-tabs",
            "nav nav-pills",
            "nav nav-underline",
            "nav-item",
            "",
            "",
            "",
            "",
            "btn-close",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "popover-header",
            "",
            "btn-close",
            "popover-body",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "nav",
            "bg-body-tertiary border rounded",
            "nav-pills",
            "nav-underline",
            "nav-pills bg-body-tertiary rounded",
            "nav-item",
            "nav-link",
            "",
            "",
            "dropdown-menu",
            "",
            "dropdown-item",
            "dropdown-divider",
            "active",
            "",
            "",
            "",
            "",
            "",
            "breadcrumb",
            "breadcrumb-item",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "active",
            "card",
            "card-header",
            "card-title fs-5 mb-0",
            "visually-hidden",
            "",
            "fs-5",
            "card-body",
            "",
            "",
            "card-footer",
            "",
            "",
            "",
            "table table-sm table-hover",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "text-body-secondary",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "form-control",
            "",
            "",
            "table table-sm",
            "form-control",
            "",
            "btn-toolbar",
            "btn-toolbar",
            "btn-group btn-group-sm",
            "btn btn-outline-secondary",
            "active",
            "dropdown-menu",
            "dropdown-item",
            "active",
            "dropdown-divider",
            "",
            "form-text",
            "",
            "form-label",
            "form-control form-control-sm",
            "form-check",
            "form-check-input",
            "invalid-feedback d-block",
            "",
            "",
            "",
            "",
            "form-text",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "dropdown-menu",
            "",
            "dropdown-header",
            "dropdown-item",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "form-control",
            "card",
            "card-header",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "form-control",
            "",
            "form-control",
            "form-control font-monospace",
            "btn btn-secondary",
        ],
    ),
    (
        "daisyui",
        Some(&crate::assets::LOOK_DAISYUI_CSS),
        [
            "btn",
            "btn-primary",
            "",
            "btn-ghost",
            "btn-error",
            "btn-sm",
            "",
            "btn-lg",
            "btn-square",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "modal-box",
            "",
            "",
            "btn btn-sm btn-circle btn-ghost",
            "",
            "modal-action",
            "",
            "table",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "checkbox checkbox-sm",
            "checkbox checkbox-sm",
            "checkbox checkbox-sm",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "join",
            "",
            "join-item btn btn-sm",
            "",
            "btn btn-sm btn-ghost",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "bg-base-100 rounded-box",
            "",
            "",
            "btn btn-sm",
            "btn-primary",
            "",
            "",
            "",
            "",
            "modal-box",
            "modal-action",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "badge badge-neutral badge-sm",
            "",
            "select",
            "",
            "",
            "",
            "bg-base-100 rounded-box",
            "input input-sm",
            "",
            "",
            "menu-title",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "input",
            "",
            "btn btn-ghost btn-sm btn-square",
            "",
            "bg-base-100 rounded-box",
            "",
            "btn btn-ghost btn-sm btn-square",
            "btn btn-ghost btn-sm",
            "btn btn-ghost btn-sm btn-square",
            "",
            "",
            "btn btn-ghost btn-sm btn-square",
            "",
            "",
            "btn btn-ghost btn-sm",
            "",
            "btn btn-ghost btn-sm",
            "",
            "input input-sm",
            "input input-sm",
            "",
            "btn btn-sm",
            "",
            "btn btn-ghost btn-sm",
            "btn btn-ghost btn-sm",
            "btn btn-ghost btn-sm",
            "",
            "input",
            "",
            "",
            "bg-base-100 rounded-box",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "badge badge-soft badge-primary",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "alert alert-soft",
            "alert-success",
            "alert-info",
            "alert-warning",
            "alert-error",
            "",
            "",
            "",
            "",
            "btn btn-sm btn-circle btn-ghost",
            "",
            "",
            "",
            "card card-border bg-base-100",
            "",
            "",
            "",
            "input input-sm",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "btn btn-sm",
            "",
            "",
            "",
            "",
            "progress progress-primary",
            "",
            "",
            "",
            "",
            "card card-dash",
            "border-primary",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "text-error",
            "border-error",
            "text-error",
            "",
            "",
            "text-success",
            "text-error",
            "",
            "",
            "",
            "",
            "",
            "",
            "card card-border bg-base-100",
            "border-success",
            "border-error",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "sr-only",
            "alert alert-warning",
            "",
            "",
            "",
            "",
            "card card-border bg-base-100",
            "",
            "",
            "card-body",
            "",
            "card card-border bg-base-100",
            "",
            "",
            "card-body",
            "btn btn-sm btn-circle btn-ghost",
            "",
            "",
            "",
            "",
            "tabs",
            "tabs-lift",
            "tabs-box",
            "tabs-border",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "tabs tabs-lift",
            "tabs tabs-box",
            "tabs tabs-border",
            "tab",
            "",
            "",
            "",
            "",
            "btn btn-xs btn-circle btn-ghost",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "btn btn-xs btn-circle btn-ghost",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "menu",
            "bg-base-200 rounded-box",
            "",
            "",
            "bg-base-200 rounded-box",
            "",
            "",
            "",
            "",
            "menu bg-base-100 rounded-box",
            "",
            "",
            "",
            "menu-active",
            "",
            "breadcrumbs",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "card card-border bg-base-100",
            "",
            "card-title",
            "",
            "",
            "",
            "card-body",
            "",
            "",
            "card-actions",
            "",
            "",
            "",
            "table table-sm",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "textarea",
            "",
            "",
            "table table-sm",
            "textarea",
            "",
            "",
            "",
            "join",
            "btn btn-sm btn-ghost join-item",
            "btn-active",
            "bg-base-100 rounded-box",
            "",
            "",
            "",
            "",
            "",
            "",
            "label",
            "input input-sm",
            "",
            "checkbox checkbox-sm",
            "text-error",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "bg-base-100 rounded-box",
            "",
            "menu-title",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "input",
            "card card-border bg-base-100",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "input",
            "",
            "input",
            "textarea",
            "btn",
        ],
    ),
];

impl Part {
    /// `button`, of the base aspect.
    pub const BUTTON: Part = Part(0);
    /// `button-primary`, of the color aspect.
    pub const BUTTON_PRIMARY: Part = Part(1);
    /// `button-secondary`, of the color aspect.
    pub const BUTTON_SECONDARY: Part = Part(2);
    /// `button-ghost`, of the color aspect.
    pub const BUTTON_GHOST: Part = Part(3);
    /// `button-danger`, of the color aspect.
    pub const BUTTON_DANGER: Part = Part(4);
    /// `button-small`, of the size aspect.
    pub const BUTTON_SMALL: Part = Part(5);
    /// `button-medium`, of the size aspect.
    pub const BUTTON_MEDIUM: Part = Part(6);
    /// `button-large`, of the size aspect.
    pub const BUTTON_LARGE: Part = Part(7);
    /// `button-icon-only`, of the size aspect.
    pub const BUTTON_ICON_ONLY: Part = Part(8);
    /// `button-icon`, of the base aspect.
    pub const BUTTON_ICON: Part = Part(9);
    /// `button-label`, of the base aspect.
    pub const BUTTON_LABEL: Part = Part(10);
    /// `button-bar`, of the base aspect.
    pub const BUTTON_BAR: Part = Part(11);
    /// `dialog-theme`, of the base aspect.
    pub const DIALOG_THEME: Part = Part(12);
    /// `dialog-overlay`, of the base aspect.
    pub const DIALOG_OVERLAY: Part = Part(13);
    /// `dialog`, of the base aspect.
    pub const DIALOG: Part = Part(14);
    /// `dialog-small`, of the size aspect.
    pub const DIALOG_SMALL: Part = Part(15);
    /// `dialog-medium`, of the size aspect.
    pub const DIALOG_MEDIUM: Part = Part(16);
    /// `dialog-large`, of the size aspect.
    pub const DIALOG_LARGE: Part = Part(17);
    /// `dialog-content`, of the base aspect.
    pub const DIALOG_CONTENT: Part = Part(18);
    /// `dialog-header`, of the base aspect.
    pub const DIALOG_HEADER: Part = Part(19);
    /// `dialog-title`, of the base aspect.
    pub const DIALOG_TITLE: Part = Part(20);
    /// `dialog-close`, of the base aspect.
    pub const DIALOG_CLOSE: Part = Part(21);
    /// `dialog-body`, of the base aspect.
    pub const DIALOG_BODY: Part = Part(22);
    /// `dialog-footer`, of the base aspect.
    pub const DIALOG_FOOTER: Part = Part(23);
    /// `table-host`, of the base aspect.
    pub const TABLE_HOST: Part = Part(24);
    /// `table`, of the base aspect.
    pub const TABLE: Part = Part(25);
    /// `table-veil`, of the base aspect.
    pub const TABLE_VEIL: Part = Part(26);
    /// `table-headers`, of the base aspect.
    pub const TABLE_HEADERS: Part = Part(27);
    /// `table-header`, of the base aspect.
    pub const TABLE_HEADER: Part = Part(28);
    /// `table-header-ascending`, of the state aspect.
    pub const TABLE_HEADER_ASCENDING: Part = Part(29);
    /// `table-header-descending`, of the state aspect.
    pub const TABLE_HEADER_DESCENDING: Part = Part(30);
    /// `table-header-unsorted`, of the state aspect.
    pub const TABLE_HEADER_UNSORTED: Part = Part(31);
    /// `table-sort`, of the base aspect.
    pub const TABLE_SORT: Part = Part(32);
    /// `table-sort-title`, of the base aspect.
    pub const TABLE_SORT_TITLE: Part = Part(33);
    /// `table-sort-arrows`, of the base aspect.
    pub const TABLE_SORT_ARROWS: Part = Part(34);
    /// `table-sort-ascending`, of the base aspect.
    pub const TABLE_SORT_ASCENDING: Part = Part(35);
    /// `table-sort-descending`, of the base aspect.
    pub const TABLE_SORT_DESCENDING: Part = Part(36);
    /// `table-filler`, of the base aspect.
    pub const TABLE_FILLER: Part = Part(37);
    /// `table-footer`, of the base aspect.
    pub const TABLE_FOOTER: Part = Part(38);
    /// `table-selection`, of the base aspect.
    pub const TABLE_SELECTION: Part = Part(39);
    /// `table-select`, of the base aspect.
    pub const TABLE_SELECT: Part = Part(40);
    /// `table-select-page`, of the base aspect.
    pub const TABLE_SELECT_PAGE: Part = Part(41);
    /// `table-check`, of the base aspect.
    pub const TABLE_CHECK: Part = Part(42);
    /// `table-body`, of the base aspect.
    pub const TABLE_BODY: Part = Part(43);
    /// `table-body-row`, of the base aspect.
    pub const TABLE_BODY_ROW: Part = Part(44);
    /// `table-body-cell`, of the base aspect.
    pub const TABLE_BODY_CELL: Part = Part(45);
    /// `table-rows`, of the base aspect.
    pub const TABLE_ROWS: Part = Part(46);
    /// `table-row-odd`, of the base aspect.
    pub const TABLE_ROW_ODD: Part = Part(47);
    /// `table-row-even`, of the base aspect.
    pub const TABLE_ROW_EVEN: Part = Part(48);
    /// `table-row-selected`, of the state aspect.
    pub const TABLE_ROW_SELECTED: Part = Part(49);
    /// `table-navigation-row`, of the base aspect.
    pub const TABLE_NAVIGATION_ROW: Part = Part(50);
    /// `table-navigation`, of the base aspect.
    pub const TABLE_NAVIGATION: Part = Part(51);
    /// `table-navigation-prefix`, of the base aspect.
    pub const TABLE_NAVIGATION_PREFIX: Part = Part(52);
    /// `table-paging`, of the base aspect.
    pub const TABLE_PAGING: Part = Part(53);
    /// `table-navigator-label`, of the base aspect.
    pub const TABLE_NAVIGATOR_LABEL: Part = Part(54);
    /// `table-navigator`, of the base aspect.
    pub const TABLE_NAVIGATOR: Part = Part(55);
    /// `table-pages`, of the base aspect.
    pub const TABLE_PAGES: Part = Part(56);
    /// `table-page`, of the base aspect.
    pub const TABLE_PAGE: Part = Part(57);
    /// `table-page-link`, of the base aspect.
    pub const TABLE_PAGE_LINK: Part = Part(58);
    /// `table-actions`, of the base aspect.
    pub const TABLE_ACTIONS: Part = Part(59);
    /// `table-action`, of the base aspect.
    pub const TABLE_ACTION: Part = Part(60);
    /// `table-icon-action`, of the base aspect.
    pub const TABLE_ICON_ACTION: Part = Part(61);
    /// `table-export`, of the base aspect.
    pub const TABLE_EXPORT: Part = Part(62);
    /// `table-export-xlsx`, of the base aspect.
    pub const TABLE_EXPORT_XLSX: Part = Part(63);
    /// `table-page-size`, of the base aspect.
    pub const TABLE_PAGE_SIZE: Part = Part(64);
    /// `table-selection-toolbar`, of the base aspect.
    pub const TABLE_SELECTION_TOOLBAR: Part = Part(65);
    /// `table-selection-count`, of the base aspect.
    pub const TABLE_SELECTION_COUNT: Part = Part(66);
    /// `table-selection-clear`, of the base aspect.
    pub const TABLE_SELECTION_CLEAR: Part = Part(67);
    /// `table-column-chooser`, of the base aspect.
    pub const TABLE_COLUMN_CHOOSER: Part = Part(68);
    /// `table-column-chooser-menu`, of the base aspect.
    pub const TABLE_COLUMN_CHOOSER_MENU: Part = Part(69);
    /// `table-column-chooser-column`, of the base aspect.
    pub const TABLE_COLUMN_CHOOSER_COLUMN: Part = Part(70);
    /// `table-column-chooser-tick`, of the base aspect.
    pub const TABLE_COLUMN_CHOOSER_TICK: Part = Part(71);
    /// `table-button`, of the base aspect.
    pub const TABLE_BUTTON: Part = Part(72);
    /// `table-button-primary`, of the color aspect.
    pub const TABLE_BUTTON_PRIMARY: Part = Part(73);
    /// `table-button-secondary`, of the color aspect.
    pub const TABLE_BUTTON_SECONDARY: Part = Part(74);
    /// `table-overlay`, of the base aspect.
    pub const TABLE_OVERLAY: Part = Part(75);
    /// `table-overlay-veil`, of the base aspect.
    pub const TABLE_OVERLAY_VEIL: Part = Part(76);
    /// `table-overlay-over-rows`, of the base aspect.
    pub const TABLE_OVERLAY_OVER_ROWS: Part = Part(77);
    /// `table-overlay-window`, of the base aspect.
    pub const TABLE_OVERLAY_WINDOW: Part = Part(78);
    /// `table-overlay-buttons`, of the base aspect.
    pub const TABLE_OVERLAY_BUTTONS: Part = Part(79);
    /// `table-confirmation-question`, of the base aspect.
    pub const TABLE_CONFIRMATION_QUESTION: Part = Part(80);
    /// `column-mover`, of the base aspect.
    pub const COLUMN_MOVER: Part = Part(81);
    /// `column-move-ghost`, of the base aspect.
    pub const COLUMN_MOVE_GHOST: Part = Part(82);
    /// `column-drop-marker`, of the base aspect.
    pub const COLUMN_DROP_MARKER: Part = Part(83);
    /// `column-resizer`, of the base aspect.
    pub const COLUMN_RESIZER: Part = Part(84);
    /// `column-resize-guide`, of the base aspect.
    pub const COLUMN_RESIZE_GUIDE: Part = Part(85);
    /// `column-resize-band`, of the base aspect.
    pub const COLUMN_RESIZE_BAND: Part = Part(86);
    /// `column-resize-label`, of the base aspect.
    pub const COLUMN_RESIZE_LABEL: Part = Part(87);
    /// `dropdown`, of the base aspect.
    pub const DROPDOWN: Part = Part(88);
    /// `dropdown-toggle`, of the base aspect.
    pub const DROPDOWN_TOGGLE: Part = Part(89);
    /// `dropdown-value`, of the base aspect.
    pub const DROPDOWN_VALUE: Part = Part(90);
    /// `dropdown-placeholder`, of the state aspect.
    pub const DROPDOWN_PLACEHOLDER: Part = Part(91);
    /// `dropdown-arrow`, of the base aspect.
    pub const DROPDOWN_ARROW: Part = Part(92);
    /// `dropdown-menu`, of the base aspect.
    pub const DROPDOWN_MENU: Part = Part(93);
    /// `dropdown-filter`, of the base aspect.
    pub const DROPDOWN_FILTER: Part = Part(94);
    /// `dropdown-list`, of the base aspect.
    pub const DROPDOWN_LIST: Part = Part(95);
    /// `dropdown-group`, of the base aspect.
    pub const DROPDOWN_GROUP: Part = Part(96);
    /// `dropdown-group-label`, of the base aspect.
    pub const DROPDOWN_GROUP_LABEL: Part = Part(97);
    /// `dropdown-group-list`, of the base aspect.
    pub const DROPDOWN_GROUP_LIST: Part = Part(98);
    /// `dropdown-option`, of the base aspect.
    pub const DROPDOWN_OPTION: Part = Part(99);
    /// `dropdown-option-none`, of the base aspect.
    pub const DROPDOWN_OPTION_NONE: Part = Part(100);
    /// `dropdown-option-active`, of the state aspect.
    pub const DROPDOWN_OPTION_ACTIVE: Part = Part(101);
    /// `dropdown-check`, of the base aspect.
    pub const DROPDOWN_CHECK: Part = Part(102);
    /// `dropdown-text`, of the base aspect.
    pub const DROPDOWN_TEXT: Part = Part(103);
    /// `dropdown-empty`, of the base aspect.
    pub const DROPDOWN_EMPTY: Part = Part(104);
    /// `datepicker`, of the base aspect.
    pub const DATEPICKER: Part = Part(105);
    /// `datepicker-field`, of the base aspect.
    pub const DATEPICKER_FIELD: Part = Part(106);
    /// `datepicker-text`, of the base aspect.
    pub const DATEPICKER_TEXT: Part = Part(107);
    /// `datepicker-toggle`, of the base aspect.
    pub const DATEPICKER_TOGGLE: Part = Part(108);
    /// `datepicker-icon`, of the base aspect.
    pub const DATEPICKER_ICON: Part = Part(109);
    /// `datepicker-popup`, of the base aspect.
    pub const DATEPICKER_POPUP: Part = Part(110);
    /// `datepicker-header`, of the base aspect.
    pub const DATEPICKER_HEADER: Part = Part(111);
    /// `datepicker-previous`, of the base aspect.
    pub const DATEPICKER_PREVIOUS: Part = Part(112);
    /// `datepicker-title`, of the base aspect.
    pub const DATEPICKER_TITLE: Part = Part(113);
    /// `datepicker-next`, of the base aspect.
    pub const DATEPICKER_NEXT: Part = Part(114);
    /// `datepicker-body`, of the base aspect.
    pub const DATEPICKER_BODY: Part = Part(115);
    /// `datepicker-days`, of the base aspect.
    pub const DATEPICKER_DAYS: Part = Part(116);
    /// `datepicker-day`, of the base aspect.
    pub const DATEPICKER_DAY: Part = Part(117);
    /// `datepicker-day-outside`, of the state aspect.
    pub const DATEPICKER_DAY_OUTSIDE: Part = Part(118);
    /// `datepicker-months`, of the base aspect.
    pub const DATEPICKER_MONTHS: Part = Part(119);
    /// `datepicker-month`, of the base aspect.
    pub const DATEPICKER_MONTH: Part = Part(120);
    /// `datepicker-years`, of the base aspect.
    pub const DATEPICKER_YEARS: Part = Part(121);
    /// `datepicker-year`, of the base aspect.
    pub const DATEPICKER_YEAR: Part = Part(122);
    /// `datepicker-clock`, of the base aspect.
    pub const DATEPICKER_CLOCK: Part = Part(123);
    /// `datepicker-hour`, of the base aspect.
    pub const DATEPICKER_HOUR: Part = Part(124);
    /// `datepicker-minute`, of the base aspect.
    pub const DATEPICKER_MINUTE: Part = Part(125);
    /// `datepicker-colon`, of the base aspect.
    pub const DATEPICKER_COLON: Part = Part(126);
    /// `datepicker-period`, of the base aspect.
    pub const DATEPICKER_PERIOD: Part = Part(127);
    /// `datepicker-footer`, of the base aspect.
    pub const DATEPICKER_FOOTER: Part = Part(128);
    /// `datepicker-today`, of the base aspect.
    pub const DATEPICKER_TODAY: Part = Part(129);
    /// `datepicker-clear`, of the base aspect.
    pub const DATEPICKER_CLEAR: Part = Part(130);
    /// `datepicker-close`, of the base aspect.
    pub const DATEPICKER_CLOSE: Part = Part(131);
    /// `autocomplete`, of the base aspect.
    pub const AUTOCOMPLETE: Part = Part(132);
    /// `autocomplete-field`, of the base aspect.
    pub const AUTOCOMPLETE_FIELD: Part = Part(133);
    /// `autocomplete-chips`, of the base aspect.
    pub const AUTOCOMPLETE_CHIPS: Part = Part(134);
    /// `autocomplete-text`, of the base aspect.
    pub const AUTOCOMPLETE_TEXT: Part = Part(135);
    /// `autocomplete-menu`, of the base aspect.
    pub const AUTOCOMPLETE_MENU: Part = Part(136);
    /// `autocomplete-list`, of the base aspect.
    pub const AUTOCOMPLETE_LIST: Part = Part(137);
    /// `autocomplete-option`, of the base aspect.
    pub const AUTOCOMPLETE_OPTION: Part = Part(138);
    /// `autocomplete-option-active`, of the state aspect.
    pub const AUTOCOMPLETE_OPTION_ACTIVE: Part = Part(139);
    /// `autocomplete-content`, of the base aspect.
    pub const AUTOCOMPLETE_CONTENT: Part = Part(140);
    /// `autocomplete-actions`, of the base aspect.
    pub const AUTOCOMPLETE_ACTIONS: Part = Part(141);
    /// `autocomplete-action`, of the base aspect.
    pub const AUTOCOMPLETE_ACTION: Part = Part(142);
    /// `autocomplete-status`, of the base aspect.
    pub const AUTOCOMPLETE_STATUS: Part = Part(143);
    /// `autocomplete-tooltip`, of the base aspect.
    pub const AUTOCOMPLETE_TOOLTIP: Part = Part(144);
    /// `chip`, of the base aspect.
    pub const CHIP: Part = Part(145);
    /// `chip-more`, of the base aspect.
    pub const CHIP_MORE: Part = Part(146);
    /// `chip-text`, of the base aspect.
    pub const CHIP_TEXT: Part = Part(147);
    /// `chip-remove`, of the base aspect.
    pub const CHIP_REMOVE: Part = Part(148);
    /// `clipboard-host`, of the base aspect.
    pub const CLIPBOARD_HOST: Part = Part(149);
    /// `clipboard-copied`, of the base aspect.
    pub const CLIPBOARD_COPIED: Part = Part(150);
    /// `clipboard-status`, of the base aspect.
    pub const CLIPBOARD_STATUS: Part = Part(151);
    /// `list`, of the base aspect.
    pub const LIST: Part = Part(152);
    /// `list-item`, of the base aspect.
    pub const LIST_ITEM: Part = Part(153);
    /// `list-status`, of the base aspect.
    pub const LIST_STATUS: Part = Part(154);
    /// `notifications`, of the base aspect.
    pub const NOTIFICATIONS: Part = Part(155);
    /// `notification-stack`, of the base aspect.
    pub const NOTIFICATION_STACK: Part = Part(156);
    /// `notification`, of the base aspect.
    pub const NOTIFICATION: Part = Part(157);
    /// `notification-success`, of the color aspect.
    pub const NOTIFICATION_SUCCESS: Part = Part(158);
    /// `notification-info`, of the color aspect.
    pub const NOTIFICATION_INFO: Part = Part(159);
    /// `notification-warning`, of the color aspect.
    pub const NOTIFICATION_WARNING: Part = Part(160);
    /// `notification-error`, of the color aspect.
    pub const NOTIFICATION_ERROR: Part = Part(161);
    /// `notification-note`, of the color aspect.
    pub const NOTIFICATION_NOTE: Part = Part(162);
    /// `notification-header`, of the base aspect.
    pub const NOTIFICATION_HEADER: Part = Part(163);
    /// `notification-icon`, of the base aspect.
    pub const NOTIFICATION_ICON: Part = Part(164);
    /// `notification-title`, of the base aspect.
    pub const NOTIFICATION_TITLE: Part = Part(165);
    /// `notification-close`, of the base aspect.
    pub const NOTIFICATION_CLOSE: Part = Part(166);
    /// `notification-body`, of the base aspect.
    pub const NOTIFICATION_BODY: Part = Part(167);
    /// `notification-countdown`, of the base aspect.
    pub const NOTIFICATION_COUNTDOWN: Part = Part(168);
    /// `palette`, of the base aspect.
    pub const PALETTE: Part = Part(169);
    /// `palette-side`, of the base aspect.
    pub const PALETTE_SIDE: Part = Part(170);
    /// `palette-available`, of the base aspect.
    pub const PALETTE_AVAILABLE: Part = Part(171);
    /// `palette-selected`, of the base aspect.
    pub const PALETTE_SELECTED: Part = Part(172);
    /// `palette-title`, of the base aspect.
    pub const PALETTE_TITLE: Part = Part(173);
    /// `palette-filter`, of the base aspect.
    pub const PALETTE_FILTER: Part = Part(174);
    /// `palette-list`, of the base aspect.
    pub const PALETTE_LIST: Part = Part(175);
    /// `palette-item`, of the base aspect.
    pub const PALETTE_ITEM: Part = Part(176);
    /// `palette-item-active`, of the state aspect.
    pub const PALETTE_ITEM_ACTIVE: Part = Part(177);
    /// `palette-number`, of the base aspect.
    pub const PALETTE_NUMBER: Part = Part(178);
    /// `palette-text`, of the base aspect.
    pub const PALETTE_TEXT: Part = Part(179);
    /// `palette-match`, of the base aspect.
    pub const PALETTE_MATCH: Part = Part(180);
    /// `palette-empty`, of the base aspect.
    pub const PALETTE_EMPTY: Part = Part(181);
    /// `palette-buttons`, of the base aspect.
    pub const PALETTE_BUTTONS: Part = Part(182);
    /// `palette-order`, of the base aspect.
    pub const PALETTE_ORDER: Part = Part(183);
    /// `palette-button`, of the base aspect.
    pub const PALETTE_BUTTON: Part = Part(184);
    /// `palette-arrow`, of the base aspect.
    pub const PALETTE_ARROW: Part = Part(185);
    /// `palette-ghost`, of the base aspect.
    pub const PALETTE_GHOST: Part = Part(186);
    /// `palette-marker`, of the base aspect.
    pub const PALETTE_MARKER: Part = Part(187);
    /// `progress`, of the base aspect.
    pub const PROGRESS: Part = Part(188);
    /// `progress-value`, of the base aspect.
    pub const PROGRESS_VALUE: Part = Part(189);
    /// `progress-label`, of the base aspect.
    pub const PROGRESS_LABEL: Part = Part(190);
    /// `progress-still`, of the base aspect.
    pub const PROGRESS_STILL: Part = Part(191);
    /// `file-picker`, of the base aspect.
    pub const FILE_PICKER: Part = Part(192);
    /// `file-picker-choose`, of the base aspect.
    pub const FILE_PICKER_CHOOSE: Part = Part(193);
    /// `file-picker-zone`, of the base aspect.
    pub const FILE_PICKER_ZONE: Part = Part(194);
    /// `file-picker-zone-over`, of the state aspect.
    pub const FILE_PICKER_ZONE_OVER: Part = Part(195);
    /// `file-picker-icon`, of the base aspect.
    pub const FILE_PICKER_ICON: Part = Part(196);
    /// `file-picker-prompt`, of the base aspect.
    pub const FILE_PICKER_PROMPT: Part = Part(197);
    /// `file-picker-summary`, of the base aspect.
    pub const FILE_PICKER_SUMMARY: Part = Part(198);
    /// `file-picker-clear`, of the base aspect.
    pub const FILE_PICKER_CLEAR: Part = Part(199);
    /// `file-picker-files`, of the base aspect.
    pub const FILE_PICKER_FILES: Part = Part(200);
    /// `file-picker-file`, of the base aspect.
    pub const FILE_PICKER_FILE: Part = Part(201);
    /// `file-picker-name`, of the base aspect.
    pub const FILE_PICKER_NAME: Part = Part(202);
    /// `file-picker-size`, of the base aspect.
    pub const FILE_PICKER_SIZE: Part = Part(203);
    /// `file-picker-remove`, of the base aspect.
    pub const FILE_PICKER_REMOVE: Part = Part(204);
    /// `file-picker-file-invalid`, of the state aspect.
    pub const FILE_PICKER_FILE_INVALID: Part = Part(205);
    /// `file-picker-zone-invalid`, of the state aspect.
    pub const FILE_PICKER_ZONE_INVALID: Part = Part(206);
    /// `file-picker-error`, of the base aspect.
    pub const FILE_PICKER_ERROR: Part = Part(207);
    /// `upload-progress`, of the base aspect.
    pub const UPLOAD_PROGRESS: Part = Part(208);
    /// `upload-status`, of the base aspect.
    pub const UPLOAD_STATUS: Part = Part(209);
    /// `upload-status-done`, of the state aspect.
    pub const UPLOAD_STATUS_DONE: Part = Part(210);
    /// `upload-status-failed`, of the state aspect.
    pub const UPLOAD_STATUS_FAILED: Part = Part(211);
    /// `resumable-upload`, of the base aspect.
    pub const RESUMABLE_UPLOAD: Part = Part(212);
    /// `resumable-upload-toolbar`, of the base aspect.
    pub const RESUMABLE_UPLOAD_TOOLBAR: Part = Part(213);
    /// `resumable-upload-pause-all`, of the base aspect.
    pub const RESUMABLE_UPLOAD_PAUSE_ALL: Part = Part(214);
    /// `resumable-upload-resume-all`, of the base aspect.
    pub const RESUMABLE_UPLOAD_RESUME_ALL: Part = Part(215);
    /// `resumable-upload-clear`, of the base aspect.
    pub const RESUMABLE_UPLOAD_CLEAR: Part = Part(216);
    /// `resumable-upload-list`, of the base aspect.
    pub const RESUMABLE_UPLOAD_LIST: Part = Part(217);
    /// `resumable-upload-item`, of the base aspect.
    pub const RESUMABLE_UPLOAD_ITEM: Part = Part(218);
    /// `resumable-upload-item-done`, of the state aspect.
    pub const RESUMABLE_UPLOAD_ITEM_DONE: Part = Part(219);
    /// `resumable-upload-item-failed`, of the state aspect.
    pub const RESUMABLE_UPLOAD_ITEM_FAILED: Part = Part(220);
    /// `resumable-upload-item-paused`, of the state aspect.
    pub const RESUMABLE_UPLOAD_ITEM_PAUSED: Part = Part(221);
    /// `resumable-upload-head`, of the base aspect.
    pub const RESUMABLE_UPLOAD_HEAD: Part = Part(222);
    /// `resumable-upload-name`, of the base aspect.
    pub const RESUMABLE_UPLOAD_NAME: Part = Part(223);
    /// `resumable-upload-size`, of the base aspect.
    pub const RESUMABLE_UPLOAD_SIZE: Part = Part(224);
    /// `resumable-upload-actions`, of the base aspect.
    pub const RESUMABLE_UPLOAD_ACTIONS: Part = Part(225);
    /// `resumable-upload-play`, of the base aspect.
    pub const RESUMABLE_UPLOAD_PLAY: Part = Part(226);
    /// `resumable-upload-pause`, of the base aspect.
    pub const RESUMABLE_UPLOAD_PAUSE: Part = Part(227);
    /// `resumable-upload-stop`, of the base aspect.
    pub const RESUMABLE_UPLOAD_STOP: Part = Part(228);
    /// `resumable-upload-announcer`, of the base aspect.
    pub const RESUMABLE_UPLOAD_ANNOUNCER: Part = Part(229);
    /// `resumable-upload-question`, of the base aspect.
    pub const RESUMABLE_UPLOAD_QUESTION: Part = Part(230);
    /// `resumable-upload-question-text`, of the base aspect.
    pub const RESUMABLE_UPLOAD_QUESTION_TEXT: Part = Part(231);
    /// `resumable-upload-question-actions`, of the base aspect.
    pub const RESUMABLE_UPLOAD_QUESTION_ACTIONS: Part = Part(232);
    /// `resumable-upload-question-resume`, of the base aspect.
    pub const RESUMABLE_UPLOAD_QUESTION_RESUME: Part = Part(233);
    /// `resumable-upload-question-cancel`, of the base aspect.
    pub const RESUMABLE_UPLOAD_QUESTION_CANCEL: Part = Part(234);
    /// `collapsible-frame`, of the base aspect.
    pub const COLLAPSIBLE_FRAME: Part = Part(235);
    /// `collapsible`, of the base aspect.
    pub const COLLAPSIBLE: Part = Part(236);
    /// `collapsible-title`, of the base aspect.
    pub const COLLAPSIBLE_TITLE: Part = Part(237);
    /// `collapsible-body`, of the base aspect.
    pub const COLLAPSIBLE_BODY: Part = Part(238);
    /// `collapsible-actions`, of the base aspect.
    pub const COLLAPSIBLE_ACTIONS: Part = Part(239);
    /// `floating-panel`, of the base aspect.
    pub const FLOATING_PANEL: Part = Part(240);
    /// `floating-panel-header`, of the base aspect.
    pub const FLOATING_PANEL_HEADER: Part = Part(241);
    /// `floating-panel-title`, of the base aspect.
    pub const FLOATING_PANEL_TITLE: Part = Part(242);
    /// `floating-panel-body`, of the base aspect.
    pub const FLOATING_PANEL_BODY: Part = Part(243);
    /// `floating-panel-close`, of the base aspect.
    pub const FLOATING_PANEL_CLOSE: Part = Part(244);
    /// `tabs`, of the base aspect.
    pub const TABS: Part = Part(245);
    /// `tabs-tabs`, of the base aspect.
    pub const TABS_TABS: Part = Part(246);
    /// `tabs-pills`, of the base aspect.
    pub const TABS_PILLS: Part = Part(247);
    /// `tabs-underline`, of the base aspect.
    pub const TABS_UNDERLINE: Part = Part(248);
    /// `tab-row`, of the base aspect.
    pub const TAB_ROW: Part = Part(249);
    /// `tab-row-tabs`, of the base aspect.
    pub const TAB_ROW_TABS: Part = Part(250);
    /// `tab-row-pills`, of the base aspect.
    pub const TAB_ROW_PILLS: Part = Part(251);
    /// `tab-row-underline`, of the base aspect.
    pub const TAB_ROW_UNDERLINE: Part = Part(252);
    /// `tabs-segmented`, of the base aspect.
    pub const TABS_SEGMENTED: Part = Part(253);
    /// `tabs-folder`, of the base aspect.
    pub const TABS_FOLDER: Part = Part(254);
    /// `tabs-lifted`, of the base aspect.
    pub const TABS_LIFTED: Part = Part(255);
    /// `tabs-sidebar`, of the base aspect.
    pub const TABS_SIDEBAR: Part = Part(256);
    /// `tabs-steps`, of the base aspect.
    pub const TABS_STEPS: Part = Part(257);
    /// `tabs-cards`, of the base aspect.
    pub const TABS_CARDS: Part = Part(258);
    /// `tabs-horizontal`, of the base aspect.
    pub const TABS_HORIZONTAL: Part = Part(259);
    /// `tabs-vertical`, of the base aspect.
    pub const TABS_VERTICAL: Part = Part(260);
    /// `tabs-list`, of the base aspect.
    pub const TABS_LIST: Part = Part(261);
    /// `tabs-list-tabs`, of the base aspect.
    pub const TABS_LIST_TABS: Part = Part(262);
    /// `tabs-list-pills`, of the base aspect.
    pub const TABS_LIST_PILLS: Part = Part(263);
    /// `tabs-list-underline`, of the base aspect.
    pub const TABS_LIST_UNDERLINE: Part = Part(264);
    /// `tab`, of the base aspect.
    pub const TAB: Part = Part(265);
    /// `tab-button`, of the base aspect.
    pub const TAB_BUTTON: Part = Part(266);
    /// `tab-icon`, of the base aspect.
    pub const TAB_ICON: Part = Part(267);
    /// `tab-title`, of the base aspect.
    pub const TAB_TITLE: Part = Part(268);
    /// `tab-actions`, of the base aspect.
    pub const TAB_ACTIONS: Part = Part(269);
    /// `tab-close`, of the base aspect.
    pub const TAB_CLOSE: Part = Part(270);
    /// `tab-mark`, of the base aspect.
    pub const TAB_MARK: Part = Part(271);
    /// `tab-modified`, of the state aspect.
    pub const TAB_MODIFIED: Part = Part(272);
    /// `tabs-panels`, of the base aspect.
    pub const TABS_PANELS: Part = Part(273);
    /// `tabs-panel`, of the base aspect.
    pub const TABS_PANEL: Part = Part(274);
    /// `tabs-confirm`, of the base aspect.
    pub const TABS_CONFIRM: Part = Part(275);
    /// `popover`, of the base aspect.
    pub const POPOVER: Part = Part(276);
    /// `popover-default`, of the color aspect.
    pub const POPOVER_DEFAULT: Part = Part(277);
    /// `popover-info`, of the color aspect.
    pub const POPOVER_INFO: Part = Part(278);
    /// `popover-success`, of the color aspect.
    pub const POPOVER_SUCCESS: Part = Part(279);
    /// `popover-warning`, of the color aspect.
    pub const POPOVER_WARNING: Part = Part(280);
    /// `popover-error`, of the color aspect.
    pub const POPOVER_ERROR: Part = Part(281);
    /// `popover-card`, of the base aspect.
    pub const POPOVER_CARD: Part = Part(282);
    /// `popover-solid`, of the base aspect.
    pub const POPOVER_SOLID: Part = Part(283);
    /// `popover-outline`, of the base aspect.
    pub const POPOVER_OUTLINE: Part = Part(284);
    /// `popover-glass`, of the base aspect.
    pub const POPOVER_GLASS: Part = Part(285);
    /// `popover-inverse`, of the base aspect.
    pub const POPOVER_INVERSE: Part = Part(286);
    /// `popover-callout`, of the base aspect.
    pub const POPOVER_CALLOUT: Part = Part(287);
    /// `popover-aurora`, of the base aspect.
    pub const POPOVER_AURORA: Part = Part(288);
    /// `popover-comic`, of the base aspect.
    pub const POPOVER_COMIC: Part = Part(289);
    /// `popover-neon`, of the base aspect.
    pub const POPOVER_NEON: Part = Part(290);
    /// `popover-arrow`, of the base aspect.
    pub const POPOVER_ARROW: Part = Part(291);
    /// `popover-header`, of the base aspect.
    pub const POPOVER_HEADER: Part = Part(292);
    /// `popover-title`, of the base aspect.
    pub const POPOVER_TITLE: Part = Part(293);
    /// `popover-close`, of the base aspect.
    pub const POPOVER_CLOSE: Part = Part(294);
    /// `popover-body`, of the base aspect.
    pub const POPOVER_BODY: Part = Part(295);
    /// `popover-content`, of the base aspect.
    pub const POPOVER_CONTENT: Part = Part(296);
    /// `menu`, of the base aspect.
    pub const MENU: Part = Part(297);
    /// `menu-horizontal`, of the base aspect.
    pub const MENU_HORIZONTAL: Part = Part(298);
    /// `menu-vertical`, of the base aspect.
    pub const MENU_VERTICAL: Part = Part(299);
    /// `menu-inline`, of the base aspect.
    pub const MENU_INLINE: Part = Part(300);
    /// `menu-bar`, of the base aspect.
    pub const MENU_BAR: Part = Part(301);
    /// `menu-pills`, of the base aspect.
    pub const MENU_PILLS: Part = Part(302);
    /// `menu-underline`, of the base aspect.
    pub const MENU_UNDERLINE: Part = Part(303);
    /// `menu-sidebar`, of the base aspect.
    pub const MENU_SIDEBAR: Part = Part(304);
    /// `menu-list`, of the base aspect.
    pub const MENU_LIST: Part = Part(305);
    /// `menu-list-bar`, of the base aspect.
    pub const MENU_LIST_BAR: Part = Part(306);
    /// `menu-list-pills`, of the base aspect.
    pub const MENU_LIST_PILLS: Part = Part(307);
    /// `menu-list-underline`, of the base aspect.
    pub const MENU_LIST_UNDERLINE: Part = Part(308);
    /// `menu-list-sidebar`, of the base aspect.
    pub const MENU_LIST_SIDEBAR: Part = Part(309);
    /// `menu-item`, of the base aspect.
    pub const MENU_ITEM: Part = Part(310);
    /// `menu-link`, of the base aspect.
    pub const MENU_LINK: Part = Part(311);
    /// `menu-icon`, of the base aspect.
    pub const MENU_ICON: Part = Part(312);
    /// `menu-label`, of the base aspect.
    pub const MENU_LABEL: Part = Part(313);
    /// `menu-submenu`, of the base aspect.
    pub const MENU_SUBMENU: Part = Part(314);
    /// `menu-submenu-item`, of the base aspect.
    pub const MENU_SUBMENU_ITEM: Part = Part(315);
    /// `menu-submenu-link`, of the base aspect.
    pub const MENU_SUBMENU_LINK: Part = Part(316);
    /// `menu-separator`, of the base aspect.
    pub const MENU_SEPARATOR: Part = Part(317);
    /// `menu-current`, of the state aspect.
    pub const MENU_CURRENT: Part = Part(318);
    /// `menu-current-parent`, of the state aspect.
    pub const MENU_CURRENT_PARENT: Part = Part(319);
    /// `breadcrumb`, of the base aspect.
    pub const BREADCRUMB: Part = Part(320);
    /// `breadcrumb-chevron`, of the base aspect.
    pub const BREADCRUMB_CHEVRON: Part = Part(321);
    /// `breadcrumb-slash`, of the base aspect.
    pub const BREADCRUMB_SLASH: Part = Part(322);
    /// `breadcrumb-arrow`, of the base aspect.
    pub const BREADCRUMB_ARROW: Part = Part(323);
    /// `breadcrumb-list`, of the base aspect.
    pub const BREADCRUMB_LIST: Part = Part(324);
    /// `breadcrumb-item`, of the base aspect.
    pub const BREADCRUMB_ITEM: Part = Part(325);
    /// `breadcrumb-link`, of the base aspect.
    pub const BREADCRUMB_LINK: Part = Part(326);
    /// `breadcrumb-page`, of the base aspect.
    pub const BREADCRUMB_PAGE: Part = Part(327);
    /// `breadcrumb-text`, of the base aspect.
    pub const BREADCRUMB_TEXT: Part = Part(328);
    /// `breadcrumb-icon`, of the base aspect.
    pub const BREADCRUMB_ICON: Part = Part(329);
    /// `breadcrumb-label`, of the base aspect.
    pub const BREADCRUMB_LABEL: Part = Part(330);
    /// `breadcrumb-more`, of the base aspect.
    pub const BREADCRUMB_MORE: Part = Part(331);
    /// `breadcrumb-more-button`, of the base aspect.
    pub const BREADCRUMB_MORE_BUTTON: Part = Part(332);
    /// `breadcrumb-current`, of the state aspect.
    pub const BREADCRUMB_CURRENT: Part = Part(333);
    /// `wizard`, of the base aspect.
    pub const WIZARD: Part = Part(334);
    /// `wizard-header`, of the base aspect.
    pub const WIZARD_HEADER: Part = Part(335);
    /// `wizard-title`, of the base aspect.
    pub const WIZARD_TITLE: Part = Part(336);
    /// `wizard-title-hidden`, of the state aspect.
    pub const WIZARD_TITLE_HIDDEN: Part = Part(337);
    /// `wizard-breadcrumb`, of the base aspect.
    pub const WIZARD_BREADCRUMB: Part = Part(338);
    /// `wizard-breadcrumb-in-title`, of the base aspect.
    pub const WIZARD_BREADCRUMB_IN_TITLE: Part = Part(339);
    /// `wizard-body`, of the base aspect.
    pub const WIZARD_BODY: Part = Part(340);
    /// `wizard-buttons`, of the base aspect.
    pub const WIZARD_BUTTONS: Part = Part(341);
    /// `wizard-buttons-top`, of the base aspect.
    pub const WIZARD_BUTTONS_TOP: Part = Part(342);
    /// `wizard-buttons-bottom`, of the base aspect.
    pub const WIZARD_BUTTONS_BOTTOM: Part = Part(343);
    /// `tree`, of the base aspect.
    pub const TREE: Part = Part(344);
    /// `tree-json`, of the base aspect.
    pub const TREE_JSON: Part = Part(345);
    /// `tree-grid`, of the base aspect.
    pub const TREE_GRID: Part = Part(346);
    /// `tree-grid-grid`, of the base aspect.
    pub const TREE_GRID_GRID: Part = Part(347);
    /// `tree-grid-row`, of the base aspect.
    pub const TREE_GRID_ROW: Part = Part(348);
    /// `tree-grid-tree-cell`, of the base aspect.
    pub const TREE_GRID_TREE_CELL: Part = Part(349);
    /// `tree-group`, of the base aspect.
    pub const TREE_GROUP: Part = Part(350);
    /// `tree-roots`, of the base aspect.
    pub const TREE_ROOTS: Part = Part(351);
    /// `tree-item`, of the base aspect.
    pub const TREE_ITEM: Part = Part(352);
    /// `tree-item-leaf`, of the state aspect.
    pub const TREE_ITEM_LEAF: Part = Part(353);
    /// `tree-item-selected`, of the state aspect.
    pub const TREE_ITEM_SELECTED: Part = Part(354);
    /// `tree-row`, of the base aspect.
    pub const TREE_ROW: Part = Part(355);
    /// `tree-toggle`, of the base aspect.
    pub const TREE_TOGGLE: Part = Part(356);
    /// `tree-icon`, of the base aspect.
    pub const TREE_ICON: Part = Part(357);
    /// `tree-content`, of the base aspect.
    pub const TREE_CONTENT: Part = Part(358);
    /// `tree-status`, of the base aspect.
    pub const TREE_STATUS: Part = Part(359);
    /// `tree-node`, of the base aspect.
    pub const TREE_NODE: Part = Part(360);
    /// `tree-node-leaf`, of the state aspect.
    pub const TREE_NODE_LEAF: Part = Part(361);
    /// `tree-node-selected`, of the state aspect.
    pub const TREE_NODE_SELECTED: Part = Part(362);
    /// `tree-node-button`, of the base aspect.
    pub const TREE_NODE_BUTTON: Part = Part(363);
    /// `tree-junction`, of the base aspect.
    pub const TREE_JUNCTION: Part = Part(364);
    /// `split`, of the base aspect.
    pub const SPLIT: Part = Part(365);
    /// `split-pane`, of the base aspect.
    pub const SPLIT_PANE: Part = Part(366);
    /// `split-first`, of the base aspect.
    pub const SPLIT_FIRST: Part = Part(367);
    /// `split-second`, of the base aspect.
    pub const SPLIT_SECOND: Part = Part(368);
    /// `split-divider`, of the base aspect.
    pub const SPLIT_DIVIDER: Part = Part(369);
    /// `split-collapse`, of the base aspect.
    pub const SPLIT_COLLAPSE: Part = Part(370);
    /// `resizable`, of the base aspect.
    pub const RESIZABLE: Part = Part(371);
    /// `resizable-handle`, of the base aspect.
    pub const RESIZABLE_HANDLE: Part = Part(372);
    /// `code-editor`, of the base aspect.
    pub const CODE_EDITOR: Part = Part(373);
    /// `code-editor-field`, of the base aspect.
    pub const CODE_EDITOR_FIELD: Part = Part(374);
    /// `markdown-preview`, of the base aspect.
    pub const MARKDOWN_PREVIEW: Part = Part(375);
    /// `markdown-preview-table`, of the base aspect.
    pub const MARKDOWN_PREVIEW_TABLE: Part = Part(376);
    /// `rich-text-editor`, of the base aspect.
    pub const RICH_TEXT_EDITOR: Part = Part(377);
    /// `rich-text-editor-field`, of the base aspect.
    pub const RICH_TEXT_EDITOR_FIELD: Part = Part(378);
    /// `rich-text-toolbar`, of the base aspect.
    pub const RICH_TEXT_TOOLBAR: Part = Part(379);
    /// `rich-text-bubble`, of the base aspect.
    pub const RICH_TEXT_BUBBLE: Part = Part(380);
    /// `rich-text-group`, of the base aspect.
    pub const RICH_TEXT_GROUP: Part = Part(381);
    /// `rich-text-tool`, of the base aspect.
    pub const RICH_TEXT_TOOL: Part = Part(382);
    /// `rich-text-tool-active`, of the state aspect.
    pub const RICH_TEXT_TOOL_ACTIVE: Part = Part(383);
    /// `rich-text-menu`, of the base aspect.
    pub const RICH_TEXT_MENU: Part = Part(384);
    /// `rich-text-menu-item`, of the base aspect.
    pub const RICH_TEXT_MENU_ITEM: Part = Part(385);
    /// `rich-text-menu-item-active`, of the state aspect.
    pub const RICH_TEXT_MENU_ITEM_ACTIVE: Part = Part(386);
    /// `rich-text-menu-separator`, of the base aspect.
    pub const RICH_TEXT_MENU_SEPARATOR: Part = Part(387);
    /// `rich-text-content`, of the base aspect.
    pub const RICH_TEXT_CONTENT: Part = Part(388);
    /// `rich-text-status`, of the base aspect.
    pub const RICH_TEXT_STATUS: Part = Part(389);
    /// `rich-text-form`, of the base aspect.
    pub const RICH_TEXT_FORM: Part = Part(390);
    /// `rich-text-form-label`, of the base aspect.
    pub const RICH_TEXT_FORM_LABEL: Part = Part(391);
    /// `rich-text-form-input`, of the base aspect.
    pub const RICH_TEXT_FORM_INPUT: Part = Part(392);
    /// `rich-text-form-check`, of the base aspect.
    pub const RICH_TEXT_FORM_CHECK: Part = Part(393);
    /// `rich-text-form-checkbox`, of the base aspect.
    pub const RICH_TEXT_FORM_CHECKBOX: Part = Part(394);
    /// `rich-text-form-error`, of the base aspect.
    pub const RICH_TEXT_FORM_ERROR: Part = Part(395);
    /// `rich-text-form-buttons`, of the base aspect.
    pub const RICH_TEXT_FORM_BUTTONS: Part = Part(396);
    /// `rich-text-view`, of the base aspect.
    pub const RICH_TEXT_VIEW: Part = Part(397);
    /// `ck-editor`, of the base aspect.
    pub const CK_EDITOR: Part = Part(398);
    /// `ck-editor-field`, of the base aspect.
    pub const CK_EDITOR_FIELD: Part = Part(399);
    /// `ck-editor-status`, of the base aspect.
    pub const CK_EDITOR_STATUS: Part = Part(400);
    /// `ck-editor-view`, of the base aspect.
    pub const CK_EDITOR_VIEW: Part = Part(401);
    /// `desktop`, of the base aspect.
    pub const DESKTOP: Part = Part(402);
    /// `desktop-area`, of the base aspect.
    pub const DESKTOP_AREA: Part = Part(403);
    /// `desktop-taskbar`, of the base aspect.
    pub const DESKTOP_TASKBAR: Part = Part(404);
    /// `desktop-tasks`, of the base aspect.
    pub const DESKTOP_TASKS: Part = Part(405);
    /// `desktop-task`, of the base aspect.
    pub const DESKTOP_TASK: Part = Part(406);
    /// `desktop-task-icon`, of the base aspect.
    pub const DESKTOP_TASK_ICON: Part = Part(407);
    /// `desktop-task-title`, of the base aspect.
    pub const DESKTOP_TASK_TITLE: Part = Part(408);
    /// `desktop-tiling`, of the base aspect.
    pub const DESKTOP_TILING: Part = Part(409);
    /// `desktop-tile`, of the base aspect.
    pub const DESKTOP_TILE: Part = Part(410);
    /// `desktop-grip`, of the base aspect.
    pub const DESKTOP_GRIP: Part = Part(411);
    /// `desktop-expand`, of the base aspect.
    pub const DESKTOP_EXPAND: Part = Part(412);
    /// `desktop-menu-button`, of the base aspect.
    pub const DESKTOP_MENU_BUTTON: Part = Part(413);
    /// `desktop-menu`, of the base aspect.
    pub const DESKTOP_MENU: Part = Part(414);
    /// `desktop-menu-group`, of the base aspect.
    pub const DESKTOP_MENU_GROUP: Part = Part(415);
    /// `desktop-menu-group-heading`, of the base aspect.
    pub const DESKTOP_MENU_GROUP_HEADING: Part = Part(416);
    /// `desktop-menu-item`, of the base aspect.
    pub const DESKTOP_MENU_ITEM: Part = Part(417);
    /// `desktop-launcher`, of the base aspect.
    pub const DESKTOP_LAUNCHER: Part = Part(418);
    /// `desktop-panes`, of the base aspect.
    pub const DESKTOP_PANES: Part = Part(419);
    /// `desktop-pane`, of the base aspect.
    pub const DESKTOP_PANE: Part = Part(420);
    /// `desktop-pane-action`, of the base aspect.
    pub const DESKTOP_PANE_ACTION: Part = Part(421);
    /// `desktop-confirm`, of the base aspect.
    pub const DESKTOP_CONFIRM: Part = Part(422);
    /// `desktop-prompt`, of the base aspect.
    pub const DESKTOP_PROMPT: Part = Part(423);
    /// `desktop-prompt-field`, of the base aspect.
    pub const DESKTOP_PROMPT_FIELD: Part = Part(424);
    /// `desktop-prompt-input`, of the base aspect.
    pub const DESKTOP_PROMPT_INPUT: Part = Part(425);
    /// `window`, of the base aspect.
    pub const WINDOW: Part = Part(426);
    /// `window-header`, of the base aspect.
    pub const WINDOW_HEADER: Part = Part(427);
    /// `window-icon`, of the base aspect.
    pub const WINDOW_ICON: Part = Part(428);
    /// `window-title`, of the base aspect.
    pub const WINDOW_TITLE: Part = Part(429);
    /// `window-body`, of the base aspect.
    pub const WINDOW_BODY: Part = Part(430);
    /// `window-controls`, of the base aspect.
    pub const WINDOW_CONTROLS: Part = Part(431);
    /// `window-control`, of the base aspect.
    pub const WINDOW_CONTROL: Part = Part(432);
    /// `window-handle`, of the base aspect.
    pub const WINDOW_HANDLE: Part = Part(433);
    /// `scrollbar`, of the base aspect.
    pub const SCROLLBAR: Part = Part(434);
    /// `scrollbar-host`, of the base aspect.
    pub const SCROLLBAR_HOST: Part = Part(435);
    /// `scrollbar-track`, of the base aspect.
    pub const SCROLLBAR_TRACK: Part = Part(436);
    /// `scrollbar-rail`, of the base aspect.
    pub const SCROLLBAR_RAIL: Part = Part(437);
    /// `scrollbar-thumb`, of the base aspect.
    pub const SCROLLBAR_THUMB: Part = Part(438);
    /// `theme-editor`, of the base aspect.
    pub const THEME_EDITOR: Part = Part(439);
    /// `theme-editor-grid`, of the base aspect.
    pub const THEME_EDITOR_GRID: Part = Part(440);
    /// `theme-editor-property`, of the base aspect.
    pub const THEME_EDITOR_PROPERTY: Part = Part(441);
    /// `theme-editor-property-text`, of the base aspect.
    pub const THEME_EDITOR_PROPERTY_TEXT: Part = Part(442);
    /// `theme-editor-property-input`, of the base aspect.
    pub const THEME_EDITOR_PROPERTY_INPUT: Part = Part(443);
    /// `theme-editor-field`, of the base aspect.
    pub const THEME_EDITOR_FIELD: Part = Part(444);
    /// `theme-editor-output`, of the base aspect.
    pub const THEME_EDITOR_OUTPUT: Part = Part(445);
    /// `theme-editor-class`, of the base aspect.
    pub const THEME_EDITOR_CLASS: Part = Part(446);
    /// `theme-editor-css`, of the base aspect.
    pub const THEME_EDITOR_CSS: Part = Part(447);
    /// `theme-editor-copy`, of the base aspect.
    pub const THEME_EDITOR_COPY: Part = Part(448);
}
