//! What each component of Wicket becomes in the skeleton of a page, by the name of its class.

/// A component of Wicket that a skeleton has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    /// A label.
    Label {
        /// Whether it shows the lines of its text apart.
        lines: bool,
        /// Whether it makes links of the addresses in its text.
        links: bool,
    },
    /// A link with `onClick`.
    Link,
    /// A button with `onSubmit`.
    Button,
    /// A link to a page by its class.
    PageLink,
    /// A container.
    Container,
    /// A form.
    Form,
    /// A field with one value.
    Field {
        /// The component of Bails.
        bails: &'static str,
        /// The type of the value, when the class says it.
        value: Option<&'static str>,
        /// Whether the class makes it required.
        required: bool,
    },
    /// A field with a value among several.
    Choice(&'static str),
    /// A list with a row for each item.
    List,
    /// The messages.
    Feedback,
}

/// The component whose class is `name`, if a skeleton has it.
pub fn known(name: &str) -> Option<Known> {
    const fn field(bails: &'static str, value: Option<&'static str>, required: bool) -> Known {
        Known::Field { bails, value, required }
    }
    const fn label(lines: bool, links: bool) -> Known {
        Known::Label { lines, links }
    }
    Some(match name {
        "Label" => label(false, false),
        "MultiLineLabel" => label(true, false),
        "SmartLinkLabel" => label(false, true),
        "SmartLinkMultiLineLabel" => label(true, true),
        "Link"
        | "StatelessLink"
        | "AjaxLink"
        | "AjaxFallbackLink"
        | "IndicatingAjaxLink"
        | "IndicatingAjaxFallbackLink" => Known::Link,
        "Button" | "SubmitLink" | "AjaxButton" | "AjaxFallbackButton" | "AjaxSubmitLink" | "IndicatingAjaxButton" => {
            Known::Button
        }
        "BookmarkablePageLink" => Known::PageLink,
        "WebMarkupContainer" => Known::Container,
        "Form" | "StatelessForm" => Known::Form,
        "TextField" => field("TextField", None, false),
        "RequiredTextField" => field("TextField", None, true),
        "NumberTextField" => field("TextField", None, false),
        "EmailTextField" | "UrlTextField" => field("TextField", Some("String"), false),
        "TextArea" => field("TextArea", None, false),
        // Required unless the page says otherwise, in Bails too.
        "PasswordTextField" => field("PasswordField", Some("String"), true),
        "CheckBox" | "AjaxCheckBox" => field("CheckBox", Some("Boolean"), false),
        "DropDownChoice" => Known::Choice("DropDownChoice"),
        "ListChoice" => Known::Choice("ListChoice"),
        "RadioChoice" => Known::Choice("RadioChoice"),
        "ListView" | "PropertyListView" | "RefreshingView" => Known::List,
        "FeedbackPanel" => Known::Feedback,
        _ => return None,
    })
}

/// Whether Wicket's component `name` reads its rows from a provider of data, for each request.
pub fn has_provider(name: &str) -> bool {
    matches!(
        name,
        "DataTable" | "DefaultDataTable" | "AjaxFallbackDefaultDataTable" | "DataView" | "GridView"
    )
}

/// The validator that Wicket's field `name` has without the page adding it, as Bails calls it.
pub fn checks(name: &str) -> Option<&'static str> {
    Some(match name {
        "EmailTextField" => "Email",
        "UrlTextField" => "Url",
        _ => return None,
    })
}

/// What to write in the place of a component a skeleton does not have, by its class `name`.
pub fn instead(name: &str) -> Option<&'static str> {
    Some(match name {
        "Fragment" => "the struct `#[template]` writes for the `<bails:fragment>`",
        "RepeatingView" => "a `RepeatingView`",
        "DataView" | "GridView" => "a `DataView` of `bails::table`",
        "DataTable" | "DefaultDataTable" | "AjaxFallbackDefaultDataTable" => "a `DataTable` of `bails::table`",
        "PagingNavigator" | "AjaxPagingNavigator" => "a `PagingNavigator` of `bails::table`",
        "OrderByBorder" | "OrderByLink" => "a `SortHeader` or a `SortLink` of `bails::table`",
        "RadioGroup" | "Radio" => "a `RadioGroup` with its `Radio`s",
        "CheckGroup" | "Check" | "CheckGroupSelector" => "a `CheckGroup` with its `Check`s",
        "CheckBoxMultipleChoice" => "a `CheckBoxMultipleChoice`",
        "ListMultipleChoice" => "a `ListMultipleChoice`",
        "FileUploadField" => "a `FileField`",
        "MultiFileUploadField" => "a `FilesField`",
        "UploadProgressBar" => "an `UploadProgress`",
        "ComponentFeedbackPanel" => "a `FeedbackPanel::of` the component",
        "AjaxLazyLoadPanel" => "a `LazyPanel`",
        "AjaxEditableLabel" => "an `EditableLabel`",
        "TabbedPanel" | "AjaxTabbedPanel" => "the `Tabs` of `antilia-widgets`",
        "HiddenField" => "a `TextField`",
        "LocalDateTextField" => "a `TextField` of a `chrono::NaiveDate`",
        "LocalDateTimeTextField" => "a `TextField` of a `chrono::NaiveDateTime`",
        _ => return None,
    })
}

/// Whether the annotation `name` says who may see or do something, by its name: one too many keeps something closed until
/// it is looked at, and one too few leaves it open.
pub fn restricts(name: &str) -> bool {
    const PARTS: &[&str] = &[
        "Admin",
        "Allowed",
        "Authenticated",
        "Authority",
        "Authoriz",
        "Deny",
        "Forbid",
        "Permission",
        "Requires",
        "Restrict",
        "Role",
        "Secur",
    ];
    let name = name.rsplit('.').next().unwrap_or(name);
    PARTS.iter().any(|part| name.contains(part)) || name == "PreFilter"
}

/// Whether Wicket's own class `name` is one that pages and panels extend.
pub fn is_base(name: &str) -> bool {
    matches!(name, "WebPage" | "GenericWebPage" | "Page" | "Panel" | "GenericPanel")
}

/// The class a page, a panel or a border of Wicket extends, as what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A page.
    Page,
    /// A panel.
    Panel,
}

/// What a class is whose first superclass outside the application is `name`.
pub fn role(name: &str) -> Option<Role> {
    if name.ends_with("Page") {
        Some(Role::Page)
    } else if name.ends_with("Panel") {
        Some(Role::Panel)
    } else {
        None
    }
}

/// The type in Rust of the values of Java's `java`: of a field of a form, or of the state.
pub fn value(java: &str) -> Option<&'static str> {
    Some(match java {
        "String" | "java.lang.String" => "String",
        "boolean" | "Boolean" => "bool",
        "byte" => "i8",
        "short" => "i16",
        "int" => "i32",
        "long" => "i64",
        "float" => "f32",
        "double" => "f64",
        // The box may hold none.
        "Byte" => "Option<i8>",
        "Short" => "Option<i16>",
        "Integer" => "Option<i32>",
        "Long" => "Option<i64>",
        "Float" => "Option<f32>",
        "Double" => "Option<f64>",
        _ => return None,
    })
}

/// The type a method of `StringValue` converts to.
pub fn converted(method: &str) -> Option<&'static str> {
    Some(match method {
        "toString" | "toOptionalString" => "String",
        "toInt" | "toInteger" | "toOptionalInteger" => "i32",
        "toLong" | "toLongObject" | "toOptionalLong" => "i64",
        "toDouble" | "toDoubleObject" | "toOptionalDouble" => "f64",
        "toBoolean" | "toBooleanObject" | "toOptionalBoolean" => "bool",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A component a skeleton has needs no advice to write it by hand.
    #[test]
    fn a_component_is_either_known_or_to_write() {
        for name in ["Label", "AjaxLink", "Form", "TextField", "ListView", "DropDownChoice"] {
            assert!(known(name).is_some() && instead(name).is_none(), "{name}");
        }
        for name in ["DataTable", "Fragment", "RadioGroup", "LocalDateTextField"] {
            assert!(known(name).is_none() && instead(name).is_some(), "{name}");
        }
        assert_eq!((known("Clock"), instead("Clock")), (None, None));
    }

    #[test]
    fn an_annotation_that_restricts_is_known_by_its_name() {
        for name in [
            "RolesAllowed",
            "jakarta.annotation.security.RolesAllowed",
            "Secured",
            "PreAuthorize",
            "PostAuthorize",
            "DenyAll",
            "RequiresRoles",
            "RequiresPermissions",
            "RequiresAuthentication",
            "AuthorizeAction",
            "AuthorizeInstantiation",
            "AdminOnly",
        ] {
            assert!(restricts(name), "{name}");
        }
        for name in [
            "Override",
            "PermitAll",
            "SpringBean",
            "MountPath",
            "RequiredArgsConstructor",
        ] {
            assert!(!restricts(name), "{name}");
        }
    }

    #[test]
    fn a_box_of_java_may_hold_none() {
        assert_eq!((value("int"), value("Integer")), (Some("i32"), Some("Option<i32>")));
        assert_eq!(value("LocalDate"), None);
    }
}
