//! The demos, in the order of Advanced Widgets' demo, then Bails' basics.

use std::ops::RangeInclusive;

/// The categories, in the home page's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    /// Applications.
    Examples,
    /// Grids, lists and trees.
    Data,
    /// Feedback to the user.
    Feedback,
    /// Form fields.
    Forms,
    /// Page layout.
    Layout,
    /// Themes and looks.
    Themes,
    /// Bails' own components.
    Basics,
}

impl Category {
    /// Every category, in order.
    pub const ALL: [Category; 7] = [
        Category::Examples,
        Category::Data,
        Category::Feedback,
        Category::Forms,
        Category::Layout,
        Category::Themes,
        Category::Basics,
    ];

    /// The key: `category-<key>` in the texts.
    pub fn key(self) -> &'static str {
        match self {
            Category::Examples => "examples",
            Category::Data => "data",
            Category::Feedback => "feedback",
            Category::Forms => "forms",
            Category::Layout => "layout",
            Category::Themes => "themes",
            Category::Basics => "basics",
        }
    }

    /// The category `key`.
    pub fn of(key: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|category| category.key() == key)
    }

    /// The category's demos.
    pub fn demos(self) -> impl Iterator<Item = &'static Demo> {
        DEMOS.iter().filter(move |demo| demo.category == self)
    }
}

/// Whether a demo is shown or coming.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Shown at `path`, by `src/<source>`.
    Shown {
        /// The address.
        path: &'static str,
        /// The code's file.
        source: &'static str,
        /// Whether it works without JavaScript.
        without_javascript: bool,
    },
    /// Coming with an issue.
    Coming {
        /// The issue.
        issue: u32,
    },
}

/// A demo; `id` names its texts, `demo-<id>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Demo {
    /// The id.
    pub id: &'static str,
    /// The category.
    pub category: Category,
    /// Shown or coming.
    pub status: Status,
}

/// The repository.
pub const REPOSITORY: &str = "https://github.com/reiern70/bails";

/// A shown demo that needs JavaScript.
const fn scripted(id: &'static str, category: Category, path: &'static str, source: &'static str) -> Demo {
    Demo {
        id,
        category,
        status: Status::Shown {
            path,
            source,
            without_javascript: false,
        },
    }
}

const fn shown(id: &'static str, category: Category, path: &'static str, source: &'static str) -> Demo {
    Demo {
        id,
        category,
        status: Status::Shown {
            path,
            source,
            without_javascript: true,
        },
    }
}

/// Every demo, in order.
pub const DEMOS: [Demo; 43] = [
    scripted("address-book", Category::Examples, "/address-book", "address_book.rs"),
    shown("shop", Category::Examples, "/shop", "shop.rs"),
    shown("json-grid", Category::Data, "/dynamic-data-table", "json_grid.rs"),
    shown("bean-grid", Category::Data, "/bean-dynamic-data-table", "bean_grid.rs"),
    shown("crud", Category::Data, "/crud", "crud.rs"),
    shown(
        "json-infinite-list",
        Category::Data,
        "/json-infinite-list",
        "json_list.rs",
    ),
    shown("tree", Category::Data, "/tree", "tree.rs"),
    shown("tree-grid", Category::Data, "/tree-grid", "tree_grid.rs"),
    scripted("master-detail", Category::Data, "/master-detail", "master_detail.rs"),
    scripted("progress-bar", Category::Feedback, "/progress-bar", "progress_bar.rs"),
    scripted(
        "notifications",
        Category::Feedback,
        "/notifications",
        "notifications.rs",
    ),
    scripted("popovers", Category::Feedback, "/popovers", "popovers.rs"),
    shown("dropdown", Category::Forms, "/dropdown", "dropdown.rs"),
    scripted("autocomplete", Category::Forms, "/autocomplete", "autocomplete.rs"),
    shown("palette", Category::Forms, "/palette", "palette.rs"),
    shown("date-picker", Category::Forms, "/date-picker", "date_picker.rs"),
    scripted("buttons", Category::Forms, "/buttons", "buttons.rs"),
    shown("downloads", Category::Forms, "/downloads", "downloads.rs"),
    shown("upload", Category::Forms, "/upload", "upload.rs"),
    scripted(
        "resumable-upload",
        Category::Forms,
        "/resumable-upload",
        "resumable_upload.rs",
    ),
    scripted("code-editor", Category::Forms, "/code-editor", "code_editor.rs"),
    scripted(
        "rich-text-editor",
        Category::Forms,
        "/rich-text-editor",
        "rich_text_editor.rs",
    ),
    shown("wizard", Category::Forms, "/wizard", "wizard.rs"),
    shown("double-submit", Category::Forms, "/double-submit", "double_submit.rs"),
    scripted("scrollbar", Category::Layout, "/scrollbar", "scrollbar.rs"),
    scripted("split-panel", Category::Layout, "/split-panel", "split_panel.rs"),
    scripted("resizable", Category::Layout, "/resizable", "resizable.rs"),
    shown("tabs", Category::Layout, "/tabs", "tabs.rs"),
    shown("menus", Category::Layout, "/menus", "menus.rs"),
    scripted("breadcrumbs", Category::Layout, "/breadcrumbs", "breadcrumbs.rs"),
    shown("modal-dialog", Category::Layout, "/modal-dialog", "modal_dialog.rs"),
    scripted("desktop", Category::Layout, "/desktop", "desktop.rs"),
    scripted("theme-editor", Category::Themes, "/theme-editor", "theme_editor.rs"),
    shown("looks", Category::Themes, "/looks", "looks.rs"),
    shown("labels", Category::Basics, "/labels", "labels.rs"),
    shown("links", Category::Basics, "/links", "links.rs"),
    shown("forms", Category::Basics, "/forms", "forms.rs"),
    shown("fields", Category::Basics, "/fields", "fields.rs"),
    shown("validation", Category::Basics, "/validation", "validation.rs"),
    shown("lists", Category::Basics, "/lists", "lists.rs"),
    shown("panels", Category::Basics, "/panels", "panels.rs"),
    scripted(
        "partial-updates",
        Category::Basics,
        "/partial-updates",
        "partial_updates.rs",
    ),
    shown("lazy-panel", Category::Basics, "/lazy-panel", "lazy_panel.rs"),
];

impl Demo {
    /// The demo `id`.
    pub fn of(id: &str) -> Option<&'static Demo> {
        DEMOS.iter().find(|demo| demo.id == id)
    }

    /// The demo the page at `source` shows; panics when there is none.
    pub fn shown_by(source: &str) -> &'static Demo {
        DEMOS
            .iter()
            .find(|demo| matches!(demo.status, Status::Shown { source: shown, .. } if shown == source))
            .unwrap_or_else(|| panic!("no demo is shown by {source}"))
    }

    /// The demos shown.
    pub fn shown() -> impl Iterator<Item = &'static Demo> {
        DEMOS.iter().filter(|demo| demo.path().is_some())
    }

    /// `demo-<id>`.
    pub fn name_key(&self) -> String {
        format!("demo-{}", self.id)
    }

    /// The title of its page: `demo-<id>-title` for those Advanced Widgets' demo titles otherwise than it names them on
    /// the home page, else the [name](Self::name_key).
    pub fn title_key(&self) -> String {
        match self.id {
            "json-infinite-list" | "shop" | "master-detail" | "modal-dialog" | "theme-editor" | "tree"
            | "tree-grid" => {
                format!("demo-{}-title", self.id)
            }
            _ => self.name_key(),
        }
    }

    /// Whether its content keeps off its title: not where Advanced Widgets' demo has no tabs of frameworks between them.
    pub fn gap(&self) -> bool {
        !matches!(
            self.id,
            "address-book"
                | "shop"
                | "bean-grid"
                | "master-detail"
                | "downloads"
                | "upload"
                | "wizard"
                | "double-submit"
                | "theme-editor"
                | "looks"
        )
    }

    /// Whether it takes files, which a visitor sends once they typed the letters of an image (#1179).
    pub fn takes_files(&self) -> bool {
        matches!(
            self.id,
            "upload" | "resumable-upload" | "rich-text-editor" | "wizard" | "forms"
        )
    }

    /// `demo-<id>-description`.
    pub fn description_key(&self) -> String {
        format!("demo-{}-description", self.id)
    }

    /// The keys of the paragraphs of the demo's explanation.
    pub fn explanation_keys(&self) -> Vec<String> {
        let paragraphs = match self.id {
            "address-book" => 9,
            "shop" => 1,
            "json-grid" => 32,
            "bean-grid" => 9,
            "json-infinite-list" => 10,
            "tree" => 7,
            "tree-grid" => 8,
            "master-detail" => 4,
            "progress-bar" => 2,
            "notifications" => 3,
            "popovers" => 3,
            "modal-dialog" => 8,
            "double-submit" => 4,
            "scrollbar" => 2,
            "resizable" => 2,
            "breadcrumbs" => 3,
            "split-panel" => 2,
            "code-editor" => 5,
            "rich-text-editor" => 3,
            "desktop" => 6,
            "tabs" => 3,
            "lazy-panel" => 2,
            "menus" => 3,
            "wizard" => 4,
            "downloads" => 4,
            "upload" => 5,
            "resumable-upload" => 6,
            "looks" => 5,
            "theme-editor" => 2,
            "dropdown" => 3,
            "autocomplete" => 6,
            "palette" => 4,
            "date-picker" => 2,
            "buttons" => 3,
            "labels" => 2,
            "links" => 3,
            "forms" => 2,
            "fields" => 2,
            "validation" => 2,
            "lists" => 2,
            "panels" => 2,
            "partial-updates" => 2,
            _ => 0,
        };
        (1..=paragraphs)
            .map(|paragraph| format!("demo-{}-explanation-{paragraph}", self.id))
            .collect()
    }

    /// The numbers of the explanation's paragraphs that are the items of its list, as Advanced Widgets' demo has them.
    pub fn explanation_items(&self) -> RangeInclusive<usize> {
        match self.id {
            "address-book" => 2..=9,
            "json-grid" => 2..=32,
            "bean-grid" => 2..=9,
            "json-infinite-list" => 2..=10,
            "tree" => 2..=7,
            "tree-grid" => 2..=8,
            "master-detail" => 2..=4,
            "modal-dialog" => 2..=7,
            _ => RangeInclusive::new(1, 0),
        }
    }

    /// The numbers of the explanation's paragraphs that start in bold, with the text `<their key>-title`.
    pub fn explanation_titled(&self) -> &'static [usize] {
        match self.id {
            "double-submit" => &[2, 3],
            "downloads" => &[2, 3, 4],
            _ => &[],
        }
    }

    /// The page's address, when shown.
    pub fn path(&self) -> Option<&'static str> {
        match self.status {
            Status::Shown { path, .. } => Some(path),
            Status::Coming { .. } => None,
        }
    }

    /// The issue's URL, when coming.
    pub fn issue_url(&self) -> Option<String> {
        match self.status {
            Status::Shown { .. } => None,
            Status::Coming { issue } => Some(format!("{REPOSITORY}/issues/{issue}")),
        }
    }

    /// The page's code on GitHub, when shown.
    pub fn source_url(&self) -> Option<String> {
        match self.status {
            Status::Shown { source, .. } => Some(format!("{REPOSITORY}/blob/main/examples/showcase/src/{source}")),
            Status::Coming { .. } => None,
        }
    }

    /// Whether it works without JavaScript.
    pub fn without_javascript(&self) -> bool {
        matches!(
            self.status,
            Status::Shown {
                without_javascript: true,
                ..
            }
        )
    }

    /// The shown demo before.
    pub fn previous(&self) -> Option<&'static Demo> {
        let shown: Vec<&Demo> = Demo::shown().collect();
        let at = shown.iter().position(|demo| demo.id == self.id)?;
        at.checked_sub(1).map(|before| shown[before])
    }

    /// The shown demo after.
    pub fn next(&self) -> Option<&'static Demo> {
        let shown: Vec<&Demo> = Demo::shown().collect();
        let at = shown.iter().position(|demo| demo.id == self.id)?;
        shown.get(at + 1).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ids_are_unique_and_keys_of_texts() {
        for (index, demo) in DEMOS.iter().enumerate() {
            assert!(
                demo.id.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'-'),
                "{}",
                demo.id
            );
            assert!(
                DEMOS[..index].iter().all(|other| other.id != demo.id),
                "{} twice",
                demo.id
            );
        }
    }

    #[test]
    fn the_categories_come_in_their_order() {
        let mut categories: Vec<Category> = DEMOS.iter().map(|demo| demo.category).collect();
        categories.dedup();
        assert_eq!(categories, Category::ALL);
    }

    #[test]
    fn the_shown_demos_link_each_other_in_their_order() {
        let notifications = Demo::of("notifications").unwrap();
        let dropdown = Demo::of("dropdown").unwrap();
        let autocomplete = Demo::of("autocomplete").unwrap();
        let palette = Demo::of("palette").unwrap();
        let date_picker = Demo::of("date-picker").unwrap();
        let modal_dialog = Demo::of("modal-dialog").unwrap();
        let theme_editor = Demo::of("theme-editor").unwrap();
        let looks = Demo::of("looks").unwrap();
        let labels = Demo::of("labels").unwrap();
        let validation = Demo::of("validation").unwrap();
        let json_grid = Demo::of("json-grid").unwrap();
        let bean_grid = Demo::of("bean-grid").unwrap();
        let address_book = Demo::of("address-book").unwrap();
        assert_eq!(address_book.previous(), None);
        let shop = Demo::of("shop").unwrap();
        assert_eq!(address_book.next(), Some(shop));
        assert_eq!(shop.next(), Some(json_grid));
        assert_eq!(json_grid.previous(), Some(shop));
        assert_eq!(json_grid.next(), Some(bean_grid));
        let tree_grid = Demo::of("tree-grid").unwrap();
        let master_detail = Demo::of("master-detail").unwrap();
        let json_list = Demo::of("json-infinite-list").unwrap();
        let crud = Demo::of("crud").unwrap();
        assert_eq!(bean_grid.next(), Some(crud));
        assert_eq!(crud.previous(), Some(bean_grid));
        assert_eq!(crud.next(), Some(json_list));
        assert_eq!(json_list.previous(), Some(crud));
        let tree = Demo::of("tree").unwrap();
        assert_eq!(json_list.next(), Some(tree));
        assert_eq!(tree.previous(), Some(json_list));
        assert_eq!(tree.next(), Some(tree_grid));
        assert_eq!(tree_grid.previous(), Some(tree));
        assert_eq!(tree_grid.next(), Some(master_detail));
        let progress_bar = Demo::of("progress-bar").unwrap();
        let popovers = Demo::of("popovers").unwrap();
        assert_eq!(master_detail.next(), Some(progress_bar));
        assert_eq!(progress_bar.previous(), Some(master_detail));
        assert_eq!(progress_bar.next(), Some(notifications));
        assert_eq!(notifications.previous(), Some(progress_bar));
        assert_eq!(notifications.next(), Some(popovers));
        assert_eq!(popovers.next(), Some(dropdown));
        assert_eq!(dropdown.previous(), Some(popovers));
        assert_eq!(dropdown.next(), Some(autocomplete));
        assert_eq!(autocomplete.next(), Some(palette));
        assert_eq!(palette.next(), Some(date_picker));
        assert_eq!(date_picker.previous(), Some(palette));
        let buttons = Demo::of("buttons").unwrap();
        assert_eq!(date_picker.next(), Some(buttons));
        assert_eq!(buttons.next(), Demo::of("downloads"));
        let desktop = Demo::of("desktop").unwrap();
        assert_eq!(modal_dialog.next(), Some(desktop));
        assert_eq!(desktop.next(), Some(theme_editor));
        assert_eq!(theme_editor.previous(), Some(desktop));
        assert_eq!(theme_editor.next(), Some(looks));
        assert_eq!(looks.next(), Some(labels));
        assert_eq!(labels.previous(), Some(looks));
        assert_eq!(validation.next(), Demo::of("lists"));
        let lazy_panel = Demo::of("lazy-panel").unwrap();
        assert_eq!(Demo::of("partial-updates").unwrap().next(), Some(lazy_panel));
        assert_eq!(lazy_panel.next(), None);
        assert_eq!(Demo::shown_by("date_picker.rs"), date_picker);
        assert_eq!(
            dropdown.source_url().as_deref(),
            Some("https://github.com/reiern70/bails/blob/main/examples/showcase/src/dropdown.rs")
        );
        assert_eq!(Demo::of("ckeditor"), None);
    }
}
