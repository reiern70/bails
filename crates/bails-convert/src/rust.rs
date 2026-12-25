//! The Rust of a skeleton (#35), written as `rustfmt` leaves it where that is easy.

use std::collections::{BTreeMap, BTreeSet};

use crate::pages::{Node, Part, Plan, Shows, What};

/// The longest line written, but for a text.
const WIDTH: usize = 100;
/// The longest chain of calls in one line.
const CHAIN: usize = 60;

/// The words of Rust that name nothing unless written `r#…`, or not even so.
const KEYWORDS: &[&str] = &[
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate", "do", "dyn",
    "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "macro",
    "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return", "self", "static", "struct", "super",
    "trait", "true", "try", "type", "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// The names a file may import, which no page's type takes.
const TAKEN: &[&str] = &[
    "Access",
    "AccessContext",
    "Args",
    "Box",
    "Button",
    "CheckBox",
    "Clone",
    "Component",
    "ComponentExt",
    "Container",
    "DataPage",
    "Default",
    "Deserialize",
    "DropDownChoice",
    "EventContext",
    "FeedbackPanel",
    "Form",
    "Handle",
    "InState",
    "Label",
    "Lens",
    "Link",
    "ListChoice",
    "ListView",
    "Loaded",
    "Option",
    "Page",
    "PageContext",
    "PageLink",
    "PasswordField",
    "RadioChoice",
    "Result",
    "Self",
    "Send",
    "Serialize",
    "Shown",
    "String",
    "Sync",
    "TextArea",
    "TextField",
    "Vec",
];

pub fn is_keyword(name: &str) -> bool {
    KEYWORDS.contains(&name)
}

/// Whether the type of a page cannot be `name`.
pub fn is_taken(name: &str) -> bool {
    TAKEN.contains(&name)
}

/// `name` as code writes it.
pub fn ident(name: &str) -> String {
    if matches!(name, "self" | "super" | "crate" | "Self") {
        format!("{name}_")
    } else if is_keyword(name) {
        format!("r#{name}")
    } else {
        name.to_owned()
    }
}

/// The words of an id, as `#[template]` splits it: at `_`, `-` and where a capital follows a small letter or a digit.
fn words(id: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut previous: Option<char> = None;
    for c in id.chars() {
        let starts = c.is_ascii_uppercase() && previous.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit());
        if c == '_' || c == '-' || starts {
            words.push(String::new());
        }
        if c != '_'
            && c != '-'
            && let Some(word) = words.last_mut()
        {
            word.push(c);
        }
        previous = Some(c);
    }
    words.retain(|word| !word.is_empty());
    words
}

/// The field that `#[template]` writes for `id`, without `r#`: `firstName` and `first-name` are `first_name`.
pub fn field(id: &str) -> String {
    let words: Vec<String> = words(id).iter().map(|word| word.to_ascii_lowercase()).collect();
    let name = words.join("_");
    if name.starts_with(|c: char| c.is_alphabetic()) {
        name
    } else {
        format!("n{name}")
    }
}

/// The struct that `#[template]` writes for `id`, with ids inside: `FirstName`.
fn camel(id: &str) -> String {
    let words = words(id).into_iter().map(|word| {
        let mut chars = word.chars();
        let first = chars.next().map(|first| first.to_ascii_uppercase());
        first.into_iter().chain(chars).collect::<String>()
    });
    words.collect()
}

/// The name of a class as a type of Rust.
pub fn type_name(class: &str) -> String {
    let words = class
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let words = words.map(|word| {
        let mut chars = word.chars();
        let first = chars.next().into_iter().flat_map(char::to_uppercase);
        first.chain(chars).collect::<String>()
    });
    words.collect()
}

/// The name of the module of a file or of a folder.
pub fn module_name(name: &str) -> String {
    let taken = |c: char| if c.is_alphanumeric() { c } else { '_' };
    let name: String = name.chars().map(taken).collect();
    let name = if name.starts_with(|c: char| c.is_numeric()) {
        format!("n{name}")
    } else {
        name
    };
    ident(&name)
}

/// The declaration of the module of the file `name`, or of the folder when `is_folder`.
pub fn declaration(name: &str, is_folder: bool) -> String {
    let module = module_name(name);
    let found = module.strip_prefix("r#").unwrap_or(&module);
    // `mod main;` in `main.rs` would find that file too.
    let twice = is_folder && matches!(name, "main" | "lib");
    // The folders of Java may have capitals, which Rust warns of.
    let allows = if name.contains(char::is_uppercase) {
        "#[allow(non_snake_case)]\n"
    } else {
        ""
    };
    if found == name && !twice {
        return format!("{allows}pub mod {module};");
    }
    let file = if is_folder { "/mod.rs" } else { ".rs" };
    format!(
        "{allows}#[path = {}]\npub mod {module};",
        string(&format!("{name}{file}"))
    )
}

/// `text` without what a comment, a string or a terminal takes for more than itself.
fn plain(text: &str) -> String {
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    text.chars().map(|c| if odd(c) { ' ' } else { c }).collect()
}

/// `text` as a string of Rust.
fn string(text: &str) -> String {
    format!("\"{}\"", plain(text).replace('\\', "\\\\").replace('"', "\\\""))
}

/// `text` with the lines after its first moved right by a step.
fn deeper(text: &str) -> String {
    text.replace('\n', "\n    ")
}

/// The names that code under the module `from` calls the module `to` by.
fn reach(from: &[String], to: &[String]) -> String {
    let folders = |module: &[String]| module.len().saturating_sub(1);
    let near = from[..folders(from)].iter().zip(&to[..folders(to)]);
    let same = near.take_while(|(a, b)| a == b).count();
    let up = std::iter::repeat_n("super".to_owned(), from.len() - same);
    let down = to[same..].iter().map(|name| module_name(name));
    up.chain(down).collect::<Vec<_>>().join("::")
}

/// Writes the file of `plan`, which uses those of `plans`; gives how many `todo!()` it has too.
pub fn write(plan: &Plan, plans: &BTreeMap<String, Plan>) -> (String, usize) {
    let mut writer = Writer {
        plan,
        plans,
        state: String::new(),
        view: format!("{}View", plan.stem),
        used: BTreeSet::from(["template", "Component"]),
        serde: false,
        todos: 0,
    };
    let items = match plan.part {
        Part::Page => writer.page(),
        Part::Layout | Part::Panel => writer.function(),
    };
    let mut out = format!(
        "//! `{}`, a skeleton that `cargo bails-convert pages` wrote from\n\
         //! `{}`: each `todo!()` names the Java it stands for.\n\n",
        plain(&plan.class),
        plain(&plan.java),
    );
    if writer.used.remove("Access") {
        out.push_str("use bails::access::{Access, AccessContext};\n");
    }
    out.push_str(&import(&writer.used));
    if writer.serde {
        out.push_str("use serde::{Deserialize, Serialize};\n");
    }
    out.push('\n');
    out.push_str(&items);
    (out, writer.todos)
}

/// The import of `names` from `bails`.
fn import(names: &BTreeSet<&str>) -> String {
    let all: Vec<&str> = names.iter().copied().collect();
    let line = format!("use bails::{{{}}};\n", all.join(", "));
    if line.len() <= WIDTH {
        return line;
    }
    let mut out = "use bails::{\n".to_owned();
    let mut line = "   ".to_owned();
    for name in all {
        if line.len() + name.len() + 2 > WIDTH {
            out.push_str(&line);
            out.push('\n');
            "   ".clone_into(&mut line);
        }
        line.push_str(&format!(" {name},"));
    }
    out + &line + "\n};\n"
}

struct Writer<'p> {
    plan: &'p Plan,
    plans: &'p BTreeMap<String, Plan>,
    /// The type of what the components read.
    state: String,
    /// The template's struct.
    view: String,
    /// The names of `bails` used.
    used: BTreeSet<&'static str>,
    serde: bool,
    todos: usize,
}

impl Writer<'_> {
    /// The type of the state of the plan at `path`, when it has one, from this module.
    fn state_of(&self, path: &str) -> Option<String> {
        let plan = &self.plans[path];
        plan.has_state
            .then(|| format!("{}::{}State", reach(&self.plan.module, &plan.module), plan.stem))
    }

    fn todo(&mut self, message: &str) -> String {
        self.todos += 1;
        let message = string(&message.replace('{', "{{").replace('}', "}}"));
        format!("todo!({message})")
    }

    /// A closure that `todo!()` is the body of.
    fn closure(&mut self, head: &str, message: &str) -> String {
        format!("{head} {{\n    {}\n}}", self.todo(message))
    }

    /// The closure of a handler.
    fn handler(&mut self, message: &str) -> String {
        self.used.insert("EventContext");
        let head = format!("|_: &mut {}, _: &mut EventContext<'_>|", self.state);
        self.closure(&head, message)
    }

    fn comments(todos: &[String]) -> String {
        todos.iter().map(|todo| format!("// TODO {}\n", plain(todo))).collect()
    }

    fn view(&self) -> String {
        format!(
            "#[template({})]\npub struct {};\n",
            string(&self.plan.template),
            self.view
        )
    }

    /// The handles of the components that a handler may render again.
    fn handles(&mut self) -> String {
        if self.plan.handles.is_empty() {
            return String::new();
        }
        self.used.insert("Handle");
        let handles = self.plan.handles.iter();
        let handles = handles.map(|handle| format!("pub const {handle}: Handle = Handle::new();\n"));
        format!(
            "\n// The components that a handler may render again, with `cx.add(&…)`.\n{}",
            handles.collect::<String>()
        )
    }

    /// The struct of the state, when there is one.
    fn state_struct(&mut self) -> String {
        if !self.plan.has_state {
            return String::new();
        }
        self.serde = true;
        let mut fields = Vec::new();
        if let Some(state) = self.plan.layout.as_ref().and_then(|layout| self.state_of(layout)) {
            fields.push(("layout".to_owned(), state));
        }
        fields.extend(self.plan.state.iter().cloned());
        self.parts(&self.plan.nodes, &mut fields);
        let what = match self.plan.part {
            Part::Page => "What the page keeps between requests",
            Part::Layout => "What the layout's components keep in the state of each page",
            Part::Panel => "What the panel keeps in the state of its page",
        };
        let mut passwords = BTreeSet::new();
        Self::passwords(&self.plan.nodes, &mut passwords);
        let fields = fields.iter().map(|(name, kind)| {
            let kept = if passwords.contains(name.as_str()) {
                "    /// Never stored with the page's state.\n    #[serde(skip)]\n"
            } else {
                ""
            };
            format!("{kept}    pub {}: {kind},\n", ident(name))
        });
        format!(
            "\n/// {what}.\n#[derive(Clone, Default, Serialize, Deserialize)]\npub struct {}State {{\n{}}}\n",
            self.plan.stem,
            fields.collect::<String>()
        )
    }

    /// Adds the fields of the state that `nodes` keep passwords in.
    fn passwords<'n>(nodes: &'n [Node], found: &mut BTreeSet<&'n str>) {
        for node in nodes {
            if let What::Field { bails, field, .. } = &node.what
                && *bails == "PasswordField"
            {
                found.insert(field);
            }
            Self::passwords(&node.children, found);
        }
    }

    /// Adds the fields of the state of the templates in `nodes`.
    fn parts(&self, nodes: &[Node], fields: &mut Vec<(String, String)>) {
        for node in nodes {
            if let What::Part { of, field } = &node.what
                && let Some(state) = self.state_of(of)
            {
                fields.push((field.clone(), state));
            }
            self.parts(&node.children, fields);
        }
    }

    fn page(&mut self) -> String {
        let plan = self.plan;
        let stem = &plan.stem;
        let kept = if plan.has_state {
            format!("{stem}State")
        } else {
            "()".to_owned()
        };
        let mut out = self.view() + &self.handles();
        let params = if plan.params.is_empty() {
            "()".to_owned()
        } else {
            format!("{stem}Params")
        };
        if !plan.params.is_empty() {
            self.serde = true;
            out.push_str(&format!(
                "\n/// The parameters of the page's URL.\n#[derive(Serialize, Deserialize)]\npub struct {params} {{\n"
            ));
            for param in &plan.params {
                if param.name != param.field {
                    out.push_str(&format!("    #[serde(rename = {})]\n", string(&param.name)));
                }
                out.push_str(&format!("    pub {}: {},\n", ident(&param.field), param.kind));
            }
            out.push_str("}\n");
        }
        out.push_str(&self.state_struct());
        self.state.clone_from(&kept);
        if plan.loads {
            self.used.insert("Loaded");
            "Shown".clone_into(&mut self.state);
            out.push_str(&format!(
                "\n/// What the page shows and does not keep, read for each request.\n// TODO: its fields\npub struct \
                 {stem}Data;\n\n/// What the components read: the state, with the data of this request.\npub type Shown \
                 = Loaded<{kept}, {stem}Data>;\n"
            ));
        }
        let page = if plan.loads { "DataPage" } else { "Page" };
        self.used.extend([page, "PageContext", "Result"]);
        let name = &plan.name;
        out.push_str(&format!("\n/// The page `{}`", plain(&plan.class)));
        for (at, (java, bails)) in plan.mounts.iter().enumerate() {
            let (java, bails) = (plain(java), plain(bails));
            let start = if at == 0 { ", mounted" } else { ", and" };
            out.push_str(&format!(
                "{start} at `{java}`:\n/// `.mount::<{name}>({})`",
                string(&bails)
            ));
        }
        out.push_str(&format!(".\npub struct {name};\n\nimpl {page} for {name} {{\n"));
        out.push_str(&format!("    type Params = {params};\n    type State = {kept};\n"));
        if plan.loads {
            out.push_str(&format!("    type Data = {stem}Data;\n"));
        }
        out.push_str(&format!(
            "\n    async fn init(_params: {params}, _cx: &PageContext<'_>) -> Result<{kept}> {{\n        "
        ));
        let init = plan.init.as_ref().map(|init| self.todo(init));
        out.push_str(&init.unwrap_or_else(|| "Ok(())".to_owned()));
        out.push_str("\n    }\n\n");
        if plan.loads {
            let message = if plan.shows.is_empty() {
                format!("what the models of `{}` load", plan.class)
            } else {
                format!("what `{}` shows: {}", plan.class, plan.shows.join("; "))
            };
            let todo = self.todo(&message);
            out.push_str(&format!(
                "    async fn load(_state: &{kept}, _cx: &PageContext<'_>) -> Result<{stem}Data> {{\n        {todo}\n    \
                 }}\n\n"
            ));
        }
        let todos = deeper(&deeper(&Self::comments(&plan.todos)));
        let tree = deeper(&deeper(&self.tree()));
        out.push_str(&format!(
            "    fn build(_state: &{state}) -> Box<dyn Component<{state}>> {{\n        {todos}Box::new({tree})\n    }}\n",
            state = self.state,
        ));
        if !plan.access.is_empty() {
            self.used.insert("Access");
            let todo = self.todo(&plan.access.join("; "));
            out.push_str(&format!(
                "\n    fn access(_params: Option<&{params}>, _cx: &AccessContext<'_>) -> Access {{\n        {todo}\n    }}\n"
            ));
        }
        out.push_str("}\n");
        out
    }

    /// The function of a layout or of a panel, for pages of any state.
    fn function(&mut self) -> String {
        let plan = self.plan;
        let mut out = self.view() + &self.handles() + &self.state_struct();
        "S".clone_into(&mut self.state);
        let tree = self.tree();
        let takes = if plan.has_state {
            self.used.insert("Lens");
            // What only fields of Java are in, no component reads yet.
            let unused = if tree.contains("state.clone()") { "" } else { "_" };
            format!(
                "\n    {unused}state: impl Lens<S, Target = {}State> + Clone + 'static,\n",
                plan.stem
            )
        } else {
            String::new()
        };
        let (what, gives) = match plan.part {
            Part::Layout => ("the layout", self.gives(plan, "")),
            Part::Panel | Part::Page => ("the panel", "impl Component<S>".to_owned()),
        };
        let where_state = if takes.is_empty() {
            ""
        } else {
            ", whose state is at `state` in the page's"
        };
        out.push_str(&format!(
            "\n/// The components of {what} `{}`{where_state}.\npub fn {}<S: Send + Sync + 'static>({takes}) -> {gives} \
             {{\n    ",
            plain(&plan.class),
            ident(&plan.name),
        ));
        out.push_str(&deeper(&Self::comments(&plan.todos)));
        out.push_str(&deeper(&tree));
        out.push_str("\n}\n");
        out
    }

    /// The type of the struct of the layout `plan`, whose module is at `module`, with components of any type.
    fn gives(&self, plan: &Plan, module: &str) -> String {
        let view = format!("{}View", plan.stem);
        let mut parts = Vec::new();
        if let Some(layout) = plan.layout.as_ref().map(|layout| &self.plans[layout]) {
            parts.push(self.gives(layout, &format!("{}::", reach(&self.plan.module, &layout.module))));
        }
        let inside = format!("{module}{}", ident(&field(&view)));
        parts.extend(plan.nodes.iter().map(|node| any(node, &inside)));
        format!("{module}{view}<{}>", parts.join(", "))
    }

    /// The template's struct, with its components.
    fn tree(&mut self) -> String {
        let plan = self.plan;
        let layout = plan.layout.as_ref().map(|layout| {
            let state = self.plans[layout].has_state.then(|| self.lens("layout"));
            let layout = &self.plans[layout];
            let state = state.unwrap_or_default();
            format!(
                "{}::{}({state})",
                reach(&plan.module, &layout.module),
                ident(&layout.name)
            )
        });
        let inside = ident(&field(&self.view));
        self.structure(&self.view.clone(), &inside, &plan.nodes, layout)
    }

    /// The struct `name` with the components `nodes`, whose own structs are in the module `inside`.
    fn structure(&mut self, name: &str, inside: &str, nodes: &[Node], layout: Option<String>) -> String {
        if nodes.is_empty() && layout.is_none() {
            return name.to_owned();
        }
        let mut out = format!("{name} {{\n");
        if let Some(layout) = layout {
            out.push_str(&format!("    layout: {layout},\n"));
        }
        for node in nodes {
            let component = self.component(node, inside);
            let written = format!(
                "{}{}: {component},",
                Self::comments(&node.todos),
                ident(&field(&node.id))
            );
            out.push_str(&format!("    {}\n", deeper(&written)));
        }
        out + "}"
    }

    /// The place of the field `name` of the state.
    fn lens(&mut self, name: &str) -> String {
        self.used.insert("lens");
        let lens = format!("lens!({}State => {})", self.plan.stem, ident(name));
        match self.plan.part {
            Part::Page if self.plan.loads => {
                self.used.insert("InState");
                format!("InState({lens})")
            }
            Part::Page => lens,
            Part::Layout | Part::Panel => format!("state.clone().then({lens})"),
        }
    }

    fn component(&mut self, node: &Node, inside: &str) -> String {
        let has_children = !node.children.is_empty();
        let children = if has_children {
            let name = format!("{inside}::{}", camel(&node.id));
            let inside = format!("{inside}::{}", ident(&field(&node.id)));
            self.structure(&name, &inside, &node.children, None)
        } else {
            "()".to_owned()
        };
        let state = self.state.clone();
        let mut calls = Vec::new();
        let mut visible: Vec<String> = Vec::new();
        let with_children = |calls: &mut Vec<String>| {
            if has_children {
                calls.push(format!("with_children({children})"));
            }
        };
        let container = if has_children {
            format!("Container::new({children})")
        } else {
            "Container::empty()".to_owned()
        };
        let head = match &node.what {
            What::Label { shows, lines, links } => {
                self.used.insert("Label");
                if *lines {
                    calls.push("multi_line()".to_owned());
                }
                if *links {
                    calls.push("links()".to_owned());
                }
                match shows {
                    Shows::Text(text) => format!("Label::new(|_: &{state}| {})", string(text)),
                    Shows::Key(key) => {
                        self.used.insert("Args");
                        format!("Label::text({}, |_: &{state}| Args::new())", string(key))
                    }
                    Shows::Todo(message) => {
                        format!(
                            "Label::new({})",
                            self.closure(&format!("|_: &{state}| -> String"), message)
                        )
                    }
                }
            }
            What::Link(message) => {
                self.used.insert("Link");
                with_children(&mut calls);
                format!("Link::new({})", self.handler(message))
            }
            What::Button { submit, error } => {
                self.used.insert("Button");
                let handler = match submit {
                    Some(submit) => self.handler(submit),
                    None => {
                        self.used.insert("EventContext");
                        format!("|_: &mut {state}, _: &mut EventContext<'_>| {{}}")
                    }
                };
                let head = format!("Button::new({handler})");
                if node.skips_validation {
                    calls.push("skip_validation()".to_owned());
                }
                if let Some(error) = error {
                    calls.push(format!("on_error({})", self.handler(error)));
                }
                with_children(&mut calls);
                head
            }
            What::PageLink { to, params } => {
                self.used.insert("PageLink");
                let plans = self.plans;
                let page = &plans[to];
                let module = reach(&self.plan.module, &page.module);
                with_children(&mut calls);
                let params = if page.params.is_empty() {
                    format!("|_: &{state}| ()")
                } else {
                    self.closure(&format!("|_: &{state}| -> {module}::{}Params", page.stem), params)
                };
                format!("PageLink::to::<{module}::{}>({params})", page.name)
            }
            What::Container => {
                self.used.insert("Container");
                container
            }
            What::Form { submit, error } => {
                self.used.insert("Form");
                if let Some(submit) = submit {
                    calls.push(format!("on_submit({})", self.handler(submit)));
                }
                if let Some(error) = error {
                    calls.push(format!("on_error({})", self.handler(error)));
                }
                format!("Form::new({children})")
            }
            What::Field {
                bails,
                field,
                choices,
                update,
            } => {
                self.used.insert(bails);
                let lens = self.lens(field);
                // A password is the one that is required by itself.
                match (*bails == "PasswordField", node.required) {
                    (false, true) => calls.push("required()".to_owned()),
                    (true, false) => calls.push("optional()".to_owned()),
                    _ => {}
                }
                if let Some(update) = update {
                    self.used.insert("ComponentExt");
                    calls.push(format!("on_update(\"change\", {})", self.handler(update)));
                }
                match choices {
                    Some((kind, message)) => {
                        let choices = self.closure(&format!("|_: &{state}| -> Vec<{kind}>"), message);
                        format!("{bails}::new({lens}, {choices})")
                    }
                    None => format!("{bails}::new({lens})"),
                }
            }
            What::List(message) => {
                self.used.insert("ListView");
                let keys = self.closure(&format!("|_: &{state}| -> Vec<u64>"), message);
                format!(
                    "ListView::new(\n    {},\n    |_key: u64| {},\n)",
                    deeper(&keys),
                    deeper(&children)
                )
            }
            What::Feedback => {
                self.used.insert("FeedbackPanel");
                "FeedbackPanel::new()".to_owned()
            }
            What::Part { of, field } => {
                let state = self.plans[of].has_state.then(|| self.lens(field));
                let plans = self.plans;
                let part = &plans[of];
                let module = reach(&self.plan.module, &part.module);
                format!("{module}::{}({})", ident(&part.name), state.unwrap_or_default())
            }
            What::Unknown(message) => {
                visible.push(message.clone());
                self.used.insert("Container");
                container
            }
        };
        visible.extend(node.visible.iter().cloned());
        // One of each: a second would take the place of the first.
        for (call, message, asks_user) in [
            ("visible_when", &visible, node.user_sees),
            ("enabled_when", &node.enabled, node.user_enables),
        ] {
            if !message.is_empty() {
                let mut message = message.join("; ");
                if asks_user {
                    message.push_str(&format!(
                        "; it asks who the user is, which no state knows: write `.needs(…)` in the place of `{call}`"
                    ));
                }
                self.used.insert("ComponentExt");
                calls.push(format!(
                    "{call}({})",
                    self.closure(&format!("|_: &{state}| -> bool"), &message)
                ));
            }
        }
        if let Some(handle) = &node.handle {
            self.used.insert("ComponentExt");
            calls.push(format!("handle({handle})"));
        }
        if node.has_placeholder {
            calls.push("with_placeholder()".to_owned());
        }
        chain(head, &calls)
    }
}

/// `head` with `calls` on it, in one line when that is short.
fn chain(head: String, calls: &[String]) -> String {
    let line = std::iter::once(&head)
        .chain(calls)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(".");
    if calls.is_empty() || (line.len() <= CHAIN && !line.contains('\n')) {
        return line;
    }
    let calls = calls.iter();
    if head.contains('\n') {
        calls.fold(head, |out, call| out + "\n." + call)
    } else {
        calls.fold(head, |out, call| out + "\n    ." + &deeper(call))
    }
}

/// The type of any component for `node`, whose own struct is in the module `inside`.
fn any(node: &Node, inside: &str) -> String {
    if node.children.is_empty() {
        return "impl Component<S>".to_owned();
    }
    let deeper = format!("{inside}::{}", ident(&field(&node.id)));
    let children: Vec<String> = node.children.iter().map(|child| any(child, &deeper)).collect();
    format!(
        "impl Component<S> + bails::WithChildren<Children = {inside}::{}<{}>>",
        camel(&node.id),
        children.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_those_of_rust() {
        for (id, expected) in [
            ("firstName", "first_name"),
            ("first-name", "first_name"),
            ("type", "r#type"),
        ] {
            assert_eq!(ident(&field(id)), expected, "{id}");
        }
        assert_eq!(declaration("order", false), "pub mod order;");
        assert_eq!(declaration("type", true), "pub mod r#type;");
        assert_eq!(declaration("shop-2", false), "#[path = \"shop-2.rs\"]\npub mod shop_2;");
        assert_eq!(
            declaration("a\"b", false),
            "#[path = \"a\\\"b.rs\"]\npub mod a_b;",
            "the name of a file ends no string"
        );
        assert_eq!(
            declaration("kittenCaptcha", true),
            "#[allow(non_snake_case)]\npub mod kittenCaptcha;"
        );
        assert_eq!(declaration("main", true), "#[path = \"main/mod.rs\"]\npub mod main;");
    }

    /// What Java holds stays inside the string, on its line.
    #[test]
    fn a_text_of_java_never_ends_its_string() {
        assert_eq!(string("a \"b\" \\ {c}\nd\u{202e}"), "\"a \\\"b\\\" \\\\ {c} d \"");
    }

    #[test]
    fn a_module_is_reached_from_another() {
        let module = |path: &str| path.split('/').map(str::to_owned).collect::<Vec<_>>();
        println!(
            "{} {}",
            reach(&module("a/b"), &module("a/c")),
            reach(&module("a/b"), &module("d"))
        );
        assert_eq!(reach(&module("a/b"), &module("a/c")), "super::c");
        assert_eq!(reach(&module("a/b"), &module("d")), "super::super::d");
    }
}
