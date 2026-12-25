//! The structure of a Java file, as far as the skeleton of a page needs it (#35): its classes, their methods and fields,
//! the objects they create and the calls they make. It is read once, from the first token to the last, and what it does
//! not know it passes over.

use std::collections::{HashMap, HashSet};

use crate::{Note, names};

/// The largest file read: one written by hand is far from it.
const MAX_SIZE: usize = 1 << 20;
/// How deep brackets may be nested.
const MAX_DEPTH: usize = 200;

/// The words before a `(` that call no method.
const NO_CALLS: &[&str] = &[
    "assert",
    "case",
    "catch",
    "do",
    "else",
    "for",
    "if",
    "return",
    "switch",
    "synchronized",
    "throw",
    "try",
    "while",
];
/// The words that say what a method does besides making its components.
const DOES_MORE: &[&str] = &["catch", "do", "for", "if", "return", "switch", "throw", "try", "while"];
const MODIFIERS: &[&str] = &[
    "private",
    "protected",
    "public",
    "final",
    "static",
    "transient",
    "volatile",
];
/// The methods that put a component into another.
pub const ADDS: &[&str] = &["add", "addOrReplace", "queue", "replace"];

/// The words before what may not run.
const CONDITIONS: &[&str] = &["catch", "else", "for", "if", "switch", "while"];
/// The methods that run what they are given only sometimes.
const SOMETIMES: &[&str] = &["forEach", "ifPresent", "ifPresentOrElse"];
/// The methods that hide or disable a component, or take it out.
pub const GATES: &[&str] = &[
    "setVisible",
    "setVisibilityAllowed",
    "setEnabled",
    "remove",
    "replaceWith",
];
/// The methods that give a component an id for the updates of a handler; the second keeps its place while it is hidden.
pub const MARKS: [&str; 2] = ["setOutputMarkupId", "setOutputMarkupPlaceholderTag"];
/// The annotations of a field that is given a service.
const GIVEN: &[&str] = &["Autowired", "EJB", "Inject", "Resource", "SpringBean"];
/// The methods whose answer depends on the user or their session.
const ASKS_USER: &[&str] = &[
    "getRoles",
    "getSession",
    "getUserPrincipal",
    "getWebSession",
    "hasAllRoles",
    "hasAnyRole",
    "hasAuthority",
    "hasPermission",
    "hasRole",
    "isActionAuthorized",
    "isAuthenticated",
    "isInstantiationAuthorized",
    "isPermitted",
    "isSignedIn",
    "isUserInRole",
];
/// The most conditions that are told of one component, and the most calls that may be on it, when it is not sure.
const MAX_TOLD: usize = 20;

/// What a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A name, a keyword or a number.
    Word,
    /// A string between quotes.
    Text,
    /// A character between quotes, or a block of text.
    Quoted,
    /// Any other character.
    Mark(char),
}

#[derive(Debug, Clone, Copy)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
    place: Place,
}

/// A place in the file, both from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// The line.
    pub line: usize,
    /// The column.
    pub column: usize,
}

impl Place {
    /// The note `message` about this place.
    pub fn note(self, message: impl Into<String>) -> Note {
        Note {
            line: self.line,
            column: self.column,
            message: message.into(),
        }
    }
}

/// A class with a name.
#[derive(Debug)]
pub struct Class {
    /// Its name, without those of the classes around it.
    pub name: String,
    /// The place of its name.
    pub place: Place,
    /// The class it extends, as written, without type arguments.
    pub extends: Option<String>,
    /// Its annotations.
    pub annotations: Vec<(String, Place)>,
}

/// Whose a method is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// A class's with a name.
    Class(usize),
    /// Of the anonymous class of a creation.
    Creation(usize),
}

/// A method or a constructor with a body.
#[derive(Debug)]
pub struct Method {
    /// Its name.
    pub name: String,
    /// The place of its name.
    pub place: Place,
    /// Whose it is.
    pub owner: Owner,
    /// The type of each parameter, without its arguments, and its name.
    pub params: Vec<(String, String)>,
    /// Whether it says `@Override`.
    pub overrides: bool,
    /// Its annotations.
    pub annotations: Vec<(String, Place)>,
    /// The last `return` before its end so far, under a condition: what follows may not run.
    returned: Option<usize>,
    /// The method whose body it is in, that of a class inside it.
    outer: Option<usize>,
    /// The first place where it does more than make components: a condition, a loop, a call of something else.
    pub more: Option<Place>,
    /// The class it names first, as `Home` in `return Home.class`.
    pub names_class: Option<String>,
    /// The token of its name.
    named: usize,
    /// The brackets of its body.
    body: (usize, usize),
}

/// A field of a class.
#[derive(Debug)]
pub struct Field {
    /// The class it is of.
    pub class: usize,
    /// Its name.
    pub name: String,
    /// Its type, as written, without white space.
    pub kind: String,
    /// The place of its name.
    pub place: Place,
    /// Whether it is `static`.
    pub is_static: bool,
    /// Whether it has an annotation, as one a container fills has.
    pub annotated: bool,
    /// Whether that annotation says that it is given a service.
    pub is_service: bool,
}

/// What a word of the code gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Name<'j> {
    /// What a variable or a field holds.
    Variable(&'j str),
    /// What a method of the class returns, or the object a constructor makes.
    Method(&'j str),
    /// Something that is not the page's own: of the application, or read anew for each request.
    Service,
    /// Something of the user or their session.
    User,
}

/// `new Type<…>(…) { … }`.
#[derive(Debug)]
pub struct Creation {
    /// The type, as written, without its arguments.
    pub kind: String,
    /// The type's arguments, or those of the variable it is given to.
    pub arguments: Vec<String>,
    /// The string that is its first argument.
    pub id: Option<String>,
    /// The place of the `new`.
    pub place: Place,
    /// The class around it.
    pub class: usize,
    /// The method around it.
    pub method: Option<usize>,
    /// Where it goes.
    pub parent: Parent,
    /// The calls on it, as the page is made.
    pub calls: Vec<usize>,
    /// The conditions it is made or added under, each the closest.
    conditions: Vec<usize>,
    /// The methods that add it, besides the one that makes it.
    added_in: Vec<usize>,
    /// The parentheses of its arguments.
    parens: (usize, usize),
    /// The variable it is given to.
    var: Option<String>,
    /// The call it is an argument of.
    call: Option<usize>,
}

/// What says that something may not run.
#[derive(Debug)]
struct Condition {
    /// The word: `if`, `else`, `?`, or a method's name.
    word: String,
    place: Place,
    /// The condition around it, or the `return` before it.
    outer: Option<usize>,
}

/// The component another is added to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parent {
    /// The object of the class around it.
    Root,
    /// The one a creation makes.
    Under(usize),
    /// The file does not say.
    Unknown,
}

/// What a method is called on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum On {
    This,
    Creation(usize),
    Variable(String),
    /// What `getPageParameters()` gives.
    Parameters,
    Other,
}

/// A call of a method.
#[derive(Debug)]
pub struct Call {
    /// The method's name.
    pub name: String,
    /// The place of the name.
    pub place: Place,
    on: On,
    class: usize,
    method: Option<usize>,
    /// The creation whose anonymous class it is in.
    inside: Option<usize>,
    /// Whether it is a statement of the method's own, not an argument nor in a lambda.
    statement: bool,
    /// The conditions it is made under: the closest around it, and the last `return` before it.
    conditions: [Option<usize>; 2],
    parens: (usize, usize),
}

/// A parameter of the page's URL that the class reads.
#[derive(Debug)]
pub struct Parameter {
    /// Its name; `None` when it is not a string there.
    pub name: Option<String>,
    /// The place of the call that reads it.
    pub place: Place,
    /// The method that converts it, as `toLong`.
    pub converted: Option<String>,
    /// Whether that method is given what to take without it.
    pub defaults: bool,
}

/// A Java file, read.
#[derive(Debug, Default)]
pub struct File {
    /// Its classes, in order.
    pub classes: Vec<Class>,
    /// The methods with a body.
    pub methods: Vec<Method>,
    /// The fields.
    pub fields: Vec<Field>,
    /// The objects created.
    pub creations: Vec<Creation>,
    /// The calls.
    pub calls: Vec<Call>,
    /// The classes imported, dotted.
    pub imports: Vec<String>,
    /// Whether it names a class that loads data for each request.
    pub loads: bool,
    /// The annotations of the package, in its `package-info.java`.
    pub package: Vec<(String, Place)>,
    /// The first name of what gives rights elsewhere than in the classes.
    pub strategy: Option<(String, Place)>,
    conditions: Vec<Condition>,
    /// The conditions by their `?`.
    ternaries: HashMap<usize, usize>,
    /// The condition a method is called under, by its class and its name.
    called: HashMap<(usize, String), usize>,
    /// The calls with which the objects of a class hide themselves, by the class.
    hides: HashMap<usize, Vec<usize>>,
    /// The classes whose objects ask for a markup id of their own, and whether for a placeholder too.
    marked: HashMap<usize, bool>,
    /// The words that the methods of the classes use, and the values of the variables: the token of the method's or the
    /// variable's name, and that of the word.
    uses: Vec<(usize, usize)>,
    /// The creations with an id, by their class and the id in Bails.
    ids: HashMap<(usize, String), Vec<usize>>,
    /// The variables and the fields that hold one, with their class.
    held: HashSet<(usize, String)>,
    source: String,
    tokens: Vec<Token>,
    /// For each bracket, the other of its pair.
    pairs: Vec<usize>,
}

/// What is between two brackets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Within {
    File,
    /// The body of a class, with a name or not, where declarations are.
    Declarations,
    /// Statements.
    Block,
    /// The arguments of a call.
    Call(usize),
    /// Anything else.
    Brackets,
}

#[derive(Debug, Clone)]
struct Level {
    within: Within,
    end: usize,
    class: Option<usize>,
    method: Option<usize>,
    inside: Option<usize>,
    /// Whether its statements are the method's own.
    own: bool,
    /// The first token of the statement or the declaration being read.
    start: usize,
    /// Whether that declaration has had its `=`.
    assigned: bool,
    /// The class whose body comes next.
    class_next: Option<usize>,
    /// The condition the statement being read is under, and the one all of them are.
    condition: Option<usize>,
    around: Option<usize>,
    /// The `return` of the statement being read.
    returns: Option<Place>,
}

impl File {
    /// Reads `source`.
    ///
    /// # Errors
    ///
    /// Where it cannot be Java, or is larger or deeper than this reads.
    pub fn read(source: &str) -> Result<Self, Note> {
        let start = Place { line: 1, column: 1 };
        if source.len() > MAX_SIZE {
            return Err(start.note(format!("it has more than {MAX_SIZE} bytes, too many to be read")));
        }
        let tokens = tokens(source)?;
        let pairs = pairs(&tokens)?;
        let mut file = Self {
            source: source.to_owned(),
            tokens,
            pairs,
            ..Self::default()
        };
        file.structure();
        file.link();
        file.find_uses();
        Ok(file)
    }

    /// The class `name`, and the first of the file when there are two.
    pub fn class(&self, name: &str) -> Option<usize> {
        self.classes.iter().position(|class| class.name == name)
    }

    fn word(&self, at: usize) -> Option<&str> {
        let token = self.tokens.get(at)?;
        (token.kind == Kind::Word).then(|| &self.source[token.start..token.end])
    }

    fn is(&self, at: usize, mark: char) -> bool {
        self.tokens.get(at).is_some_and(|token| token.kind == Kind::Mark(mark))
    }

    /// The string at `at`, when it is written without escapes.
    fn text(&self, at: usize) -> Option<&str> {
        let token = self.tokens.get(at)?;
        let text = (token.kind == Kind::Text).then(|| &self.source[token.start + 1..token.end - 1])?;
        (!text.contains('\\')).then_some(text)
    }

    /// The dotted name at `at`, and the token after it.
    fn dotted(&self, at: usize) -> Option<(String, usize)> {
        let mut name = self.word(at)?.to_owned();
        let mut next = at + 1;
        while self.is(next, '.') {
            let Some(word) = self.word(next + 1) else { break };
            name.push('.');
            name.push_str(word);
            next += 2;
        }
        Some((name, next))
    }

    /// The type arguments that start at `at`, each without white space, and the token after them. They end at the
    /// first token no type argument has.
    fn type_arguments(&self, at: usize) -> (Vec<String>, usize) {
        if !self.is(at, '<') {
            return (Vec::new(), at);
        }
        let mut arguments = vec![String::new()];
        let mut depth = 1usize;
        let mut next = at + 1;
        while let Some(token) = self.tokens.get(next) {
            match token.kind {
                Kind::Mark('<') => depth += 1,
                Kind::Mark('>') => depth -= 1,
                Kind::Mark(',') if depth == 1 => {
                    arguments.push(String::new());
                    next += 1;
                    continue;
                }
                Kind::Word if !matches!(self.word(next), Some("new" | "class")) => {}
                Kind::Mark('.' | ',' | '?' | '[' | ']' | '&') => {}
                _ => return (Vec::new(), next),
            }
            next += 1;
            if depth == 0 {
                break;
            }
            if let Some(last) = arguments.last_mut() {
                last.push_str(&self.source[token.start..token.end]);
            }
        }
        arguments.retain(|argument| !argument.is_empty());
        (arguments, next)
    }

    /// The token after the annotation at `at`, and its name.
    fn annotation(&self, at: usize) -> Option<(String, usize)> {
        let (name, next) = self.is(at, '@').then(|| self.dotted(at + 1))??;
        let next = if self.is(next, '(') { self.pairs[next] + 1 } else { next };
        Some((name, next))
    }

    /// The annotations between `from` and `to`, each with its place.
    fn annotations(&self, from: usize, to: usize) -> Vec<(String, Place)> {
        let mut annotations = Vec::new();
        let mut at = from;
        while at < to {
            if let Some((name, next)) = self.annotation(at) {
                if name != "interface" {
                    annotations.push((name, self.tokens[at].place));
                }
                at = next;
            } else {
                at += 1;
            }
        }
        annotations
    }

    /// Reads the declarations, the creations and the calls.
    fn structure(&mut self) {
        let mut levels = vec![Level {
            within: Within::File,
            end: usize::MAX,
            class: None,
            method: None,
            inside: None,
            own: false,
            start: 0,
            assigned: false,
            class_next: None,
            condition: None,
            around: None,
            returns: None,
        }];
        // The creations by the bracket that opens their arguments, and that of their anonymous class.
        let mut made: HashMap<usize, usize> = HashMap::new();
        let mut bodies: HashMap<usize, usize> = HashMap::new();
        // What a `)` or a `}` gives, to call the next method on.
        let mut given: HashMap<usize, On> = HashMap::new();
        for at in 0..self.tokens.len() {
            let Some(level) = levels.last().cloned() else { return };
            match self.tokens[at].kind {
                Kind::Word => self.word_read(at, &level, &mut levels, &mut made, &mut bodies),
                Kind::Mark('(') => {
                    let within = if made.contains_key(&at) {
                        Within::Brackets
                    } else {
                        self.call(at, &level, &given).map_or(Within::Brackets, Within::Call)
                    };
                    let end = self.pairs[at];
                    if let Some(&creation) = made.get(&at) {
                        given.insert(end, On::Creation(creation));
                        if self.is(end + 1, '{') {
                            given.insert(self.pairs[end + 1], On::Creation(creation));
                        }
                    } else if let Within::Call(call) = within {
                        given.insert(end, self.gives(call));
                    }
                    let name = self.word(at.saturating_sub(1)).unwrap_or_default();
                    let condition = if SOMETIMES.contains(&name) && level.class.is_some() {
                        let name = name.to_owned();
                        Some(self.condition(name, self.tokens[at - 1].place, level.condition))
                    } else {
                        level.condition
                    };
                    levels.push(Level {
                        within,
                        end,
                        own: false,
                        condition,
                        around: condition,
                        returns: None,
                        ..level
                    });
                }
                Kind::Mark('[') => levels.push(Level {
                    within: Within::Brackets,
                    end: self.pairs[at],
                    own: false,
                    around: level.condition,
                    returns: None,
                    ..level
                }),
                Kind::Mark('?') if self.is_ternary(at) => {
                    let condition = self.condition("?".to_owned(), self.tokens[at].place, level.condition);
                    self.ternaries.insert(at, condition);
                    if let Some(level) = levels.last_mut() {
                        level.condition = Some(condition);
                    }
                }
                Kind::Mark(',') if matches!(level.within, Within::Call(_) | Within::Brackets) => {
                    if let Some(level) = levels.last_mut() {
                        level.condition = level.around;
                    }
                }
                Kind::Mark('{') => {
                    let next = self.body(at, &level, bodies.get(&at).copied());
                    levels.push(next);
                }
                Kind::Mark(')' | ']') if at == level.end => {
                    levels.pop();
                }
                Kind::Mark('}') if at == level.end => {
                    levels.pop();
                    if let Some(around) = levels.last_mut() {
                        around.start = at + 1;
                        around.class_next = None;
                        if level.within == Within::Block && around.within == Within::Block {
                            around.condition = around.around;
                        }
                    }
                }
                Kind::Mark(mark @ ('=' | ';')) => {
                    if level.within == Within::Declarations && !level.assigned {
                        self.field(at, &level);
                    }
                    if level.within == Within::File && self.word(level.start) == Some("import") {
                        self.import(level.start);
                    }
                    if let Some(level) = levels.last_mut() {
                        level.assigned = mark == '=';
                        if mark == ';' {
                            level.start = at + 1;
                            level.condition = level.around;
                            if let (Some(place), Some(method)) = (level.returns.take(), level.method) {
                                let outer = self.methods[method].returned;
                                let returned = self.condition("return".to_owned(), place, outer);
                                self.methods[method].returned = Some(returned);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn condition(&mut self, word: String, place: Place, outer: Option<usize>) -> usize {
        self.conditions.push(Condition { word, place, outer });
        self.conditions.len() - 1
    }

    /// Whether the `?` at `at` asks something, and is no type argument.
    fn is_ternary(&self, at: usize) -> bool {
        at.checked_sub(1)
            .is_some_and(|before| !self.is(before, '<') && !self.is(before, ',') && !self.is(before, '@'))
    }

    fn import(&mut self, at: usize) {
        if let Some((name, next)) = self.dotted(at + 1)
            && self.word(at + 1) != Some("static")
        {
            let all = if self.is(next, '.') { ".*" } else { "" };
            self.imports.push(name + all);
        }
    }

    /// Reads the word at `at`: the start of a class or of a creation, or one that says a method does more.
    fn word_read(
        &mut self,
        at: usize,
        level: &Level,
        levels: &mut [Level],
        made: &mut HashMap<usize, usize>,
        bodies: &mut HashMap<usize, usize>,
    ) {
        let word = self.word(at).unwrap_or_default().to_owned();
        let after_dot = at > 0 && self.is(at - 1, '.');
        if self.strategy.is_none()
            && word.ends_with("AuthorizationStrategy")
            && self.word(level.start) != Some("import")
        {
            self.strategy = Some((word.clone(), self.tokens[at].place));
        }
        if !matches!(level.within, Within::File | Within::Declarations)
            && CONDITIONS.contains(&word.as_str())
            && !after_dot
        {
            let condition = self.condition(word.clone(), self.tokens[at].place, level.condition);
            if let Some(level) = levels.last_mut() {
                level.condition = Some(condition);
            }
        }
        match word.as_str() {
            "class" if after_dot => {
                if let Some(method) = level.method
                    && self.methods[method].names_class.is_none()
                {
                    let named = at.checked_sub(2).and_then(|at| self.word(at)).map(str::to_owned);
                    self.methods[method].names_class = named;
                }
            }
            "class" | "interface" | "enum" => self.class_read(at, level, levels),
            "record" if self.word(at + 1).is_some() && (self.is(at + 2, '(') || self.is(at + 2, '<')) => {
                self.class_read(at, level, levels);
            }
            "new" => self.creation(at, level, made, bodies),
            "package" if level.within == Within::File => self.package = self.annotations(level.start, at),
            "return" if level.own && level.condition.is_some() => {
                if let Some(level) = levels.last_mut() {
                    level.returns = Some(self.tokens[at].place);
                }
                self.does_more(at, level);
            }
            "LoadableDetachableModel" | "IDataProvider" | "SortableDataProvider" => self.loads = true,
            more if level.own && DOES_MORE.contains(&more) => self.does_more(at, level),
            _ => {}
        }
    }

    fn does_more(&mut self, at: usize, level: &Level) {
        if let Some(method) = level.method {
            let place = self.tokens[at].place;
            self.methods[method].more.get_or_insert(place);
        }
    }

    fn class_read(&mut self, at: usize, level: &Level, levels: &mut [Level]) {
        let Some(name) = self.word(at + 1).map(str::to_owned) else {
            return;
        };
        let annotations = self.annotations(level.start, at);
        let mut next = self.type_arguments(at + 2).1;
        let mut extends = None;
        while next < self.tokens.len() && !self.is(next, '{') && !self.is(next, ';') {
            match self.word(next) {
                Some("extends") => {
                    extends = self.dotted(next + 1).map(|(name, _)| name);
                    break;
                }
                Some("class") => break,
                _ => next += 1,
            }
        }
        self.classes.push(Class {
            name,
            place: self.tokens[at + 1].place,
            extends,
            annotations,
        });
        if let Some(level) = levels.last_mut() {
            level.class_next = Some(self.classes.len() - 1);
            level.start = at + 1;
        }
    }

    fn creation(
        &mut self,
        at: usize,
        level: &Level,
        made: &mut HashMap<usize, usize>,
        bodies: &mut HashMap<usize, usize>,
    ) {
        let (Some(class), Some((kind, next))) = (level.class, self.dotted(at + 1)) else {
            return;
        };
        let (mut arguments, open) = self.type_arguments(next);
        if !self.is(open, '(') {
            return;
        }
        let close = self.pairs[open];
        let assigned = at >= 2 && self.is(at - 1, '=');
        let var = assigned.then(|| self.word(at - 2)).flatten().map(str::to_owned);
        if arguments.is_empty() && var.is_some() {
            arguments = self.declared_arguments(at.saturating_sub(3));
        }
        // `add(new …)` and `add(name = new …)`.
        let first = if var.is_some() { at - 2 } else { at };
        let starts = first > 0 && (self.is(first - 1, '(') || self.is(first - 1, ','));
        let call = match level.within {
            Within::Call(call) if starts => Some(call),
            _ => None,
        };
        let alone = self.is(open + 2, ')') || self.is(open + 2, ',');
        let id = self.text(open + 1).filter(|_| alone).map(str::to_owned);
        let creation = self.creations.len();
        made.insert(open, creation);
        if self.is(close + 1, '{') {
            bodies.insert(close + 1, creation);
        }
        self.creations.push(Creation {
            kind,
            arguments,
            id,
            place: self.tokens[at].place,
            class,
            method: level.method,
            parent: Parent::Unknown,
            calls: Vec::new(),
            conditions: self.under(level).into_iter().flatten().collect(),
            added_in: Vec::new(),
            parens: (open, close),
            var,
            call,
        });
    }

    /// The conditions what `level` holds is under.
    fn under(&self, level: &Level) -> [Option<usize>; 2] {
        [
            level.condition,
            level.method.and_then(|method| self.methods[method].returned),
        ]
    }

    /// The type arguments whose `>` is at `end`, as `String` of `TextField<String> name = …`.
    fn declared_arguments(&self, end: usize) -> Vec<String> {
        const FAR: usize = 24;
        let mut depth = 0usize;
        for at in (end.saturating_sub(FAR)..=end).rev() {
            if self.is(at, '>') {
                depth += 1;
            } else if self.is(at, '<') {
                depth = depth.saturating_sub(1);
            }
            if depth == 0 {
                return if at < end {
                    self.type_arguments(at).0
                } else {
                    Vec::new()
                };
            }
        }
        Vec::new()
    }

    /// Reads the call whose arguments start at `at`, if it is one.
    fn call(&mut self, at: usize, level: &Level, given: &HashMap<usize, On>) -> Option<usize> {
        let class = level.class?;
        let name = self.word(at.checked_sub(1)?)?.to_owned();
        // A method's or an annotation's own parentheses.
        let declares = level.within == Within::Declarations && !level.assigned;
        if declares || NO_CALLS.contains(&name.as_str()) || (at >= 2 && self.is(at - 2, '@')) {
            return None;
        }
        let on = if at >= 3 && self.is(at - 2, '.') {
            match self.word(at - 3) {
                Some("this" | "super") => On::This,
                Some(word) => {
                    let whole = at < 4 || !self.is(at - 4, '.');
                    if whole || (at >= 5 && self.word(at - 5) == Some("this")) {
                        On::Variable(word.to_owned())
                    } else {
                        On::Other
                    }
                }
                None => given.get(&(at - 3)).cloned().unwrap_or(On::Other),
            }
        } else if at >= 2 && self.is(at - 2, '>') {
            On::Other
        } else {
            On::This
        };
        self.calls.push(Call {
            name,
            place: self.tokens[at - 1].place,
            on,
            class,
            method: level.method,
            inside: level.inside,
            statement: level.own,
            conditions: self.under(level),
            parens: (at, self.pairs[at]),
        });
        Some(self.calls.len() - 1)
    }

    /// What `call` gives to call the next method on: a setter gives the component it is called on.
    fn gives(&self, call: usize) -> On {
        let call = &self.calls[call];
        if call.name.starts_with("set") || ADDS.contains(&call.name.as_str()) {
            call.on.clone()
        } else if call.name == "getPageParameters" {
            On::Parameters
        } else {
            On::Other
        }
    }

    /// What the `{` at `at` starts.
    fn body(&mut self, at: usize, level: &Level, creation: Option<usize>) -> Level {
        let mut next = Level {
            within: Within::Block,
            end: self.pairs[at],
            start: at + 1,
            assigned: false,
            class_next: None,
            around: level.condition,
            returns: None,
            ..level.clone()
        };
        if creation.is_some() || level.class_next.is_some() {
            // What is around the object is told of itself.
            next.condition = None;
            next.around = None;
        }
        if creation.is_some() {
            next.within = Within::Declarations;
            next.inside = creation;
            next.own = false;
        } else if let Some(class) = level.class_next {
            next.within = Within::Declarations;
            next.class = Some(class);
            next.inside = None;
            next.own = false;
        } else if level.within == Within::Declarations
            && !level.assigned
            && let Some(method) = self.method(at, level)
        {
            next.method = Some(method);
            next.own = true;
        } else if level.within != Within::Block {
            next.own = false;
        }
        next
    }

    /// Reads the method whose body starts at `at`, if it is one's.
    fn method(&mut self, at: usize, level: &Level) -> Option<usize> {
        let class = level.class?;
        let mut next = level.start;
        while !self.is(next, '(') {
            if next >= at {
                return None;
            }
            next = match self.annotation(next) {
                Some((_, after)) => after,
                None => next + 1,
            };
        }
        let name = self.word(next.checked_sub(1)?)?.to_owned();
        let annotations = self.annotations(level.start, next);
        self.methods.push(Method {
            name,
            place: self.tokens[next - 1].place,
            owner: level.inside.map_or(Owner::Class(class), Owner::Creation),
            params: self.params(next),
            overrides: annotations.iter().any(|(name, _)| name == "Override"),
            annotations,
            returned: None,
            outer: level.method,
            named: next - 1,
            body: (at, self.pairs[at]),
            more: None,
            names_class: None,
        });
        Some(self.methods.len() - 1)
    }

    /// The parameters between the parentheses at `open`.
    fn params(&self, open: usize) -> Vec<(String, String)> {
        let mut params = Vec::new();
        let mut at = open + 1;
        while at < self.pairs[open] && params.len() < MAX_DEPTH {
            if let Some((_, next)) = self.annotation(at) {
                at = next;
                continue;
            }
            if self.word(at) == Some("final") {
                at += 1;
                continue;
            }
            let Some((kind, next)) = self.dotted(at) else {
                at += 1;
                continue;
            };
            let mut next = self.type_arguments(next).1.max(at + 1);
            while next < self.pairs[open] && self.word(next).is_none() {
                next += 1;
            }
            if let Some(name) = self.word(next).filter(|_| next < self.pairs[open]) {
                params.push((last(&kind).to_owned(), name.to_owned()));
            }
            while next < self.pairs[open] && !self.is(next, ',') {
                next += 1;
            }
            at = next + 1;
        }
        params
    }

    /// Reads the field whose declaration ends at `at`, or whose value starts there, if it is one's with a type and a
    /// name.
    fn field(&mut self, at: usize, level: &Level) {
        let (Some(class), None) = (level.class, level.inside) else {
            return;
        };
        let mut is_static = false;
        let mut annotated = false;
        let mut is_service = false;
        let mut next = level.start;
        while next < at {
            if let Some((name, after)) = self.annotation(next) {
                annotated = true;
                is_service |= GIVEN.contains(&last(&name));
                next = after;
            } else if let Some(modifier) = self.word(next).filter(|word| MODIFIERS.contains(word)) {
                is_static |= modifier == "static";
                next += 1;
            } else {
                break;
            }
        }
        let Some((mut kind, after)) = self.dotted(next) else {
            return;
        };
        let (arguments, mut after) = self.type_arguments(after);
        if !arguments.is_empty() {
            kind = format!("{kind}<{}>", arguments.join(","));
        }
        while self.is(after, '[') && self.is(after + 1, ']') {
            kind.push_str("[]");
            after += 2;
        }
        if after + 1 == at
            && let Some(name) = self.word(after)
        {
            self.fields.push(Field {
                class,
                name: name.to_owned(),
                kind,
                place: self.tokens[after].place,
                is_static,
                annotated,
                is_service,
            });
        }
    }

    /// Finds where each creation goes, and the calls on it.
    fn link(&mut self) {
        let mut vars: HashMap<(usize, &str), Vec<usize>> = HashMap::new();
        for (at, creation) in self.creations.iter().enumerate() {
            if let Some(var) = &creation.var {
                vars.entry((creation.class, var)).or_default().push(at);
            }
        }
        // The creation that the variable of a call holds: of several, the one of its method.
        let held = |class: usize, var: &str, method: Option<usize>| -> Option<usize> {
            let all = vars.get(&(class, var))?;
            if let [only] = all[..] {
                return Some(only);
            }
            // More would make the search long, and tell nothing.
            let mut near = all
                .iter()
                .take(MAX_DEPTH)
                .filter(|at| self.creations[**at].method == method);
            let only = *near.next()?;
            near.next().is_none().then_some(only)
        };
        // All it may hold, when that is not sure.
        let may_hold = |class: usize, var: &str, method: Option<usize>| -> Vec<usize> {
            let all = vars.get(&(class, var)).map_or(&[][..], Vec::as_slice);
            let all = &all[..all.len().min(MAX_DEPTH)];
            let near = all.iter().filter(|at| self.creations[**at].method == method);
            let near: Vec<usize> = near.copied().collect();
            if near.is_empty() { all.to_vec() } else { near }
        };
        let mut conditions = vec![Vec::new(); self.creations.len()];
        let mut added_in = vec![Vec::new(); self.creations.len()];
        let mut removed = Vec::new();
        let mut hides: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut marked: HashMap<usize, bool> = HashMap::new();
        let mut parents = vec![Parent::Unknown; self.creations.len()];
        let mut calls = vec![Vec::new(); self.creations.len()];
        let mut more = Vec::new();
        for (at, call) in self.calls.iter().enumerate() {
            let component = match &call.on {
                On::Creation(creation) => Some(*creation),
                On::Variable(var) => held(call.class, var, call.method),
                On::This | On::Parameters | On::Other => None,
            };
            let on_itself = call.on == On::This && call.method.is_none_or(|m| self.methods[m].name == "onInitialize");
            let of_class = |method: usize| matches!(self.methods[method].owner, Owner::Class(_));
            if let Some(creation) = component {
                let makes = matches!(call.on, On::Creation(_))
                    || call.method == self.creations[creation].method
                    || call.method.is_some_and(of_class);
                if makes {
                    calls[creation].push(at);
                }
            } else if let Some(creation) = call.inside.filter(|_| on_itself) {
                calls[creation].push(at);
            }
            let itself = call.on == On::This && call.inside.is_none() && call.method.is_some_and(of_class);
            if itself && MARKS.contains(&call.name.as_str()) && !self.is_word(call, "false") {
                *marked.entry(call.class).or_default() |= call.name == MARKS[1];
            }
            let gates = GATES.contains(&call.name.as_str());
            if gates && component.is_none() {
                if let On::Variable(var) = &call.on {
                    for creation in may_hold(call.class, var, call.method) {
                        if calls[creation].len() < MAX_TOLD {
                            calls[creation].push(at);
                        }
                    }
                } else if call.on == On::This && call.inside.is_none() && call.name.starts_with("set") {
                    let hides = hides.entry(call.class).or_default();
                    if hides.len() <= MAX_TOLD && !self.is_word(call, "true") {
                        hides.push(at);
                    }
                }
            }
            if call.name == "remove" && call.method.is_none_or(of_class) {
                removed.push(at);
            }
            if call.statement
                && component.is_none()
                && !(call.on == On::This && makes_components(&call.name))
                && let Some(method) = call.method
            {
                more.push((method, call.place));
            }
            if !ADDS.contains(&call.name.as_str()) {
                continue;
            }
            for (var, asked) in self.variables(call) {
                for creation in may_hold(call.class, var, call.method) {
                    let told: &mut Vec<usize> = &mut conditions[creation];
                    for condition in call.conditions.into_iter().chain([asked]).flatten() {
                        if told.len() < MAX_TOLD && !told.contains(&condition) {
                            told.push(condition);
                        }
                    }
                    let methods: &mut Vec<usize> = &mut added_in[creation];
                    if methods.len() < MAX_TOLD {
                        methods.extend(call.method);
                    }
                }
            }
            let Some(parent) = self.added_to(call, &held) else {
                continue;
            };
            let mut next = call.parens.0 + 1;
            while next < call.parens.1 {
                // An argument that is a variable's name alone.
                let ends = self.is(next + 1, ',') || next + 1 == call.parens.1;
                if let Some(var) = self.word(next).filter(|_| ends)
                    && let Some(creation) = held(call.class, var, call.method)
                    && parents[creation] == Parent::Unknown
                {
                    parents[creation] = parent;
                }
                while next < call.parens.1 && !self.is(next, ',') {
                    let opens = self.is(next, '(') || self.is(next, '{') || self.is(next, '[');
                    next = if opens { self.pairs[next] + 1 } else { next + 1 };
                }
                next += 1;
            }
        }
        for (at, creation) in self.creations.iter().enumerate() {
            if let Some(call) = creation.call.map(|call| &self.calls[call])
                && ADDS.contains(&call.name.as_str())
                && let Some(parent) = self.added_to(call, &held)
            {
                parents[at] = parent;
            }
        }
        let taken: Vec<(usize, usize)> = removed
            .iter()
            .flat_map(|at| {
                let call = &self.calls[*at];
                let vars = self.variables(call);
                let held = vars
                    .into_iter()
                    .flat_map(|(var, _)| may_hold(call.class, var, call.method));
                held.map(|creation| (creation, *at)).collect::<Vec<_>>()
            })
            .collect();
        for (creation, call) in taken {
            if calls[creation].len() < MAX_TOLD {
                calls[creation].push(call);
            }
        }
        for (((creation, parent), calls), (conditions, methods)) in self
            .creations
            .iter_mut()
            .zip(parents)
            .zip(calls)
            .zip(conditions.into_iter().zip(added_in))
        {
            creation.parent = parent;
            creation.calls = calls;
            creation.conditions.extend(conditions);
            creation.added_in = methods;
        }
        self.hides = hides;
        self.marked = marked;
        for (at, creation) in self.creations.iter().enumerate() {
            if let Some(id) = &creation.id {
                self.ids.entry((creation.class, names::id(id))).or_default().push(at);
                self.held
                    .extend(creation.var.iter().map(|var| (creation.class, var.clone())));
            }
        }
        // `remove("id")`.
        for at in removed {
            let call = &self.calls[at];
            let Some(id) = self.text(call.parens.0 + 1) else {
                continue;
            };
            for creation in self
                .ids
                .get(&(call.class, names::id(id)))
                .into_iter()
                .flatten()
                .take(MAX_DEPTH)
            {
                let calls = &mut self.creations[*creation].calls;
                if calls.len() < MAX_TOLD {
                    calls.push(at);
                }
            }
        }
        self.find_called();
        for (method, place) in more {
            let first = &mut self.methods[method].more;
            *first = Some(first.map_or(place, |first| first.min(place)));
        }
    }

    /// Finds what the methods and the values of the variables use.
    fn find_uses(&mut self) {
        let of_classes = self.methods.iter();
        let mut methods = of_classes
            .filter(|method| matches!(method.owner, Owner::Class(_)))
            .peekable();
        let mut around: Vec<&Method> = Vec::new();
        // The variable whose value is being read, and how deep in brackets.
        let mut value: Option<(usize, usize)> = None;
        let mut uses = Vec::new();
        for at in 0..self.tokens.len() {
            while around.last().is_some_and(|method| method.body.1 < at) {
                around.pop();
            }
            if let Some(method) = methods.next_if(|method| method.body.0 == at) {
                around.push(method);
            }
            match self.tokens[at].kind {
                Kind::Word if self.named(at).is_some() => {
                    uses.extend(around.last().map(|method| (method.named, at)));
                    uses.extend(value.map(|(variable, _)| (variable, at)));
                }
                Kind::Mark('=') if !self.is(at + 1, '=') => {
                    if let Some(variable) = at.checked_sub(1).filter(|before| self.word(*before).is_some()) {
                        value = Some((variable, 0));
                    }
                }
                Kind::Mark('(' | '[' | '{') => value = value.map(|(variable, depth)| (variable, depth + 1)),
                Kind::Mark(')' | ']' | '}') => {
                    value = value.and_then(|(variable, depth)| Some((variable, depth.checked_sub(1)?)));
                }
                Kind::Mark(';' | ',') => value = value.filter(|(_, depth)| *depth > 0),
                _ => {}
            }
        }
        self.uses = uses;
    }

    /// What the word at `at` gives, unless it is of another object.
    fn named(&self, at: usize) -> Option<Name<'_>> {
        let word = self.word(at)?;
        let is_call = self.is(at + 1, '(');
        let gets = self.is(at + 1, '.') && self.word(at + 2) == Some("get") && self.is(at + 3, '(');
        if (is_call && ASKS_USER.contains(&word))
            || (gets && word.ends_with("Session"))
            || matches!(word, "SecurityContextHolder" | "SecurityUtils")
        {
            return Some(Name::User);
        }
        if (is_call && word == "getApplication")
            || (gets && word.ends_with("Application"))
            || word == "LoadableDetachableModel"
        {
            return Some(Name::Service);
        }
        let before = |far: usize| at.checked_sub(far);
        let own = |far: usize| before(far).is_some_and(|at| matches!(self.word(at), Some("this" | "super")));
        // `this::name`.
        if before(1).is_some_and(|at| self.is(at, ':')) && before(2).is_some_and(|at| self.is(at, ':')) {
            return own(3).then_some(Name::Method(word));
        }
        if before(1).is_some_and(|at| self.is(at, '.')) && !own(2) {
            return None;
        }
        Some(if is_call {
            Name::Method(word)
        } else {
            Name::Variable(word)
        })
    }

    /// Each method and variable of the file with a name that it uses.
    pub fn uses(&self) -> impl Iterator<Item = (Name<'_>, Name<'_>)> {
        let uses = self.uses.iter();
        uses.filter_map(|(user, used)| Some((self.named(*user)?, self.named(*used)?)))
    }

    fn names(&self, (open, close): (usize, usize)) -> Vec<Name<'_>> {
        (open + 1..close).filter_map(|at| self.named(at)).collect()
    }

    /// The names in the arguments of `creation`, but for the parameters of the methods around it.
    pub fn names_given(&self, creation: &Creation) -> Vec<Name<'_>> {
        let mut params = HashSet::new();
        let mut method = creation.method;
        while let Some(at) = method {
            params.extend(self.methods[at].params.iter().map(|(_, name)| name.as_str()));
            method = self.methods[at].outer;
        }
        let mut names = self.names(creation.parens);
        names.retain(|name| !matches!(name, Name::Variable(name) if params.contains(name)));
        names
    }

    /// The names in the body of `method`.
    pub fn names_in(&self, method: &Method) -> Vec<Name<'_>> {
        self.names(method.body)
    }

    /// The names in the arguments of `call`.
    pub fn names_of(&self, call: &Call) -> Vec<Name<'_>> {
        self.names(call.parens)
    }

    /// The names in the parentheses after the word at `place`, as those of an `if`.
    pub fn names_after(&self, place: Place) -> Vec<Name<'_>> {
        let found = self.tokens.binary_search_by_key(&place, |token| token.place);
        let open = found.ok().map(|at| at + 1).filter(|open| self.is(*open, '('));
        open.map_or_else(Vec::new, |open| self.names((open, self.pairs[open])))
    }

    /// Whether the objects of `class` ask for a markup id of their own, and for a placeholder too.
    pub fn marks(&self, class: usize) -> Option<bool> {
        self.marked.get(&class).copied()
    }

    /// The first call with which `method` asks for a markup id for what it is given, as the item of a row.
    pub fn marks_given(&self, method: &Method) -> Option<&Call> {
        self.calls.iter().find(|call| {
            let given = |name: &String| method.params.iter().any(|(_, param)| param == name);
            call.method.is_some_and(|at| self.methods[at].named == method.named)
                && MARKS.contains(&call.name.as_str())
                && matches!(&call.on, On::Variable(name) if given(name))
                && !self.is_word(call, "false")
        })
    }

    /// The variables whose components `call` is given, each with the `?` that chooses it.
    fn variables(&self, call: &Call) -> Vec<(&str, Option<usize>)> {
        let mut variables = Vec::new();
        let mut asked = None;
        let mut starts = true;
        let mut at = call.parens.0 + 1;
        while at < call.parens.1 {
            let after_this = self.is(at.saturating_sub(1), '.') && self.word(at.saturating_sub(2)) == Some("this");
            match self.tokens[at].kind {
                Kind::Word if (starts || after_this) && !self.is(at + 1, '(') => {
                    variables.extend(self.word(at).map(|var| (var, asked)))
                }
                Kind::Mark('?') => asked = self.ternaries.get(&at).copied(),
                Kind::Mark(',') => asked = None,
                _ => {}
            }
            starts = matches!(self.tokens[at].kind, Kind::Mark(',' | '?' | ':' | '='));
            // A component in parentheses, or after a cast.
            let opens = self.is(at, '(') || self.is(at, '{') || self.is(at, '[');
            if opens {
                at = self.pairs[at];
                starts = true;
            }
            at += 1;
        }
        variables
    }

    /// Finds the methods that are called under a condition, or by one that is.
    fn find_called(&mut self) {
        let mut callees: HashMap<(usize, &str), Vec<&str>> = HashMap::new();
        let mut left = Vec::new();
        for call in self.calls.iter().filter(|call| call.on == On::This) {
            if let Some(condition) = call.conditions.into_iter().flatten().next() {
                left.push((call.class, call.name.as_str(), condition));
            }
            if let Some(method) = call.method {
                let caller = (call.class, self.methods[method].name.as_str());
                callees.entry(caller).or_default().push(&call.name);
            }
        }
        let mut called = HashMap::new();
        left.reverse();
        while let Some((class, name, condition)) = left.pop() {
            if called.contains_key(&(class, name.to_owned())) {
                continue;
            }
            called.insert((class, name.to_owned()), condition);
            let next = callees.remove(&(class, name)).unwrap_or_default();
            left.extend(next.into_iter().map(|name| (class, name, condition)));
        }
        self.called = called;
    }

    /// The condition a method `name` is called under in `class`.
    pub fn called(&self, class: usize, name: &str) -> Vec<(&str, Place)> {
        let called = self.called.get(&(class, name.to_owned()));
        self.told(called.into_iter().copied())
    }

    /// The conditions `creation` is made or added under, as the word of each and its place.
    pub fn conditions(&self, creation: &Creation) -> Vec<(&str, Place)> {
        self.told(creation.conditions.iter().copied())
    }

    /// `conditions` and those around them, no more than are told.
    fn told(&self, conditions: impl Iterator<Item = usize>) -> Vec<(&str, Place)> {
        let mut told = Vec::new();
        for condition in conditions {
            let mut next = Some(condition);
            while let Some(condition) = next.map(|at| &self.conditions[at]).filter(|_| told.len() < MAX_TOLD) {
                let one = (condition.word.as_str(), condition.place);
                if told.contains(&one) {
                    break;
                }
                told.push(one);
                next = condition.outer;
            }
        }
        told
    }

    /// The names of the methods that make and add `creation`.
    pub fn made_in(&self, creation: &Creation) -> Vec<&str> {
        let methods = creation.method.iter().chain(&creation.added_in);
        let mut names: Vec<&str> = methods.map(|method| self.methods[*method].name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// The calls with which the objects of `class` hide or disable themselves.
    pub fn hides(&self, class: usize) -> impl Iterator<Item = &Call> {
        self.hides
            .get(&class)
            .into_iter()
            .flatten()
            .map(|call| &self.calls[*call])
    }

    /// What `call` adds its arguments to; `None` when that is no component, as the target of an Ajax request.
    fn added_to(&self, call: &Call, held: &impl Fn(usize, &str, Option<usize>) -> Option<usize>) -> Option<Parent> {
        if call.name == "queue" {
            return Some(Parent::Unknown);
        }
        match &call.on {
            On::This => Some(call.inside.map_or(Parent::Root, Parent::Under)),
            On::Creation(creation) => Some(Parent::Under(*creation)),
            On::Variable(var) => {
                let mut method = call.method;
                while let Some(at) = method {
                    let around = &self.methods[at];
                    if let Some((kind, _)) = around.params.iter().find(|(_, name)| name == var) {
                        let row = kind.ends_with("Item") || kind.ends_with("Container");
                        return row.then_some(match around.owner {
                            Owner::Class(_) => Parent::Root,
                            Owner::Creation(creation) => Parent::Under(creation),
                        });
                    }
                    method = around.outer;
                }
                Some(held(call.class, var, call.method).map_or(Parent::Unknown, Parent::Under))
            }
            On::Parameters | On::Other => Some(Parent::Unknown),
        }
    }

    /// The arguments of `creation`, each as its first and its last token.
    fn arguments(&self, parens: (usize, usize)) -> Vec<(usize, usize)> {
        let mut arguments = Vec::new();
        let mut from = parens.0 + 1;
        let mut at = from;
        while at < parens.1 {
            if self.is(at, ',') {
                arguments.push((from, at));
                from = at + 1;
            }
            let opens = self.is(at, '(') || self.is(at, '{') || self.is(at, '[');
            at = if opens { self.pairs[at] + 1 } else { at + 1 };
        }
        if from < parens.1 {
            arguments.push((from, parens.1));
        }
        arguments
    }

    /// The string that is the argument `n` of `creation`.
    pub fn text_argument(&self, creation: &Creation, n: usize) -> Option<&str> {
        let (from, to) = *self.arguments(creation.parens).get(n)?;
        self.text(from).filter(|_| from + 1 == to)
    }

    /// The key of the text that is the argument `n` of `creation`, when it says no more than that.
    pub fn key_argument(&self, creation: &Creation, n: usize) -> Option<&str> {
        let (from, to) = *self.arguments(creation.parens).get(n)?;
        let open = match (self.word(from), self.word(from + 1)) {
            (Some("getString"), _) => from + 1,
            (Some("new"), Some("ResourceModel" | "StringResourceModel")) => from + 2,
            _ => return None,
        };
        let whole = self.is(open, '(') && self.pairs[open] == open + 2 && open + 3 == to;
        self.text(open + 1).filter(|_| whole)
    }

    /// The class that is an argument of `creation`, as `Order` in `Order.class`.
    pub fn class_argument(&self, creation: &Creation) -> Option<String> {
        self.class_among(creation.parens)
    }

    fn class_among(&self, parens: (usize, usize)) -> Option<String> {
        self.arguments(parens).into_iter().find_map(|(from, to)| {
            let (name, next) = self.dotted(from)?;
            (next == to).then(|| name.strip_suffix(".class").map(str::to_owned))?
        })
    }

    /// Whether the only argument of `call` is `word`.
    pub fn is_word(&self, call: &Call, word: &str) -> bool {
        call.parens.0 + 2 == call.parens.1 && self.word(call.parens.0 + 1) == Some(word)
    }

    /// Whether all that `call` adds are components with an id, which their own ids find.
    pub fn adds_components(&self, call: &Call, held: &dyn Fn(&str) -> bool) -> bool {
        self.arguments(call.parens).into_iter().all(|(from, to)| {
            if self.word(from) == Some("new") {
                let open = self.dotted(from + 1).map(|(_, next)| self.type_arguments(next).1);
                return open.is_some_and(|open| self.is(open, '(') && self.text(open + 1).is_some());
            }
            from + 1 == to && self.word(from).is_some_and(held)
        })
    }

    /// Whether the variable or the field `var` of `class` holds something created with an id.
    pub fn holds_component(&self, class: usize, var: &str) -> bool {
        self.held.contains(&(class, var.to_owned()))
    }

    /// The creations in `class` of the component whose id in Bails is `id`.
    pub fn created(&self, class: usize, id: &str) -> &[usize] {
        self.ids.get(&(class, id.to_owned())).map_or(&[], Vec::as_slice)
    }

    /// What `call` says, in one line, cut when it is long.
    pub fn excerpt(&self, call: &Call) -> String {
        self.line(call.parens.0 - 1, call.parens.1)
    }

    /// The arguments of `creation` after its id, in one line, cut when it is long.
    pub fn after_id(&self, creation: &Creation) -> Option<String> {
        let arguments = self.arguments(creation.parens);
        let (from, _) = arguments.get(1)?;
        Some(self.line(*from, creation.parens.1 - 1))
    }

    /// The tokens from `from` to `to` in one line, cut when it is long.
    fn line(&self, from: usize, to: usize) -> String {
        const LONG: usize = 60;
        let text = &self.source[self.tokens[from].start..self.tokens[to].end];
        let mut words = String::new();
        for word in text.split_whitespace() {
            if !words.is_empty() {
                words.push(' ');
            }
            words.push_str(word);
            if words.len() > LONG {
                break;
            }
        }
        let mut chars = words.chars();
        let mut short: String = chars.by_ref().take(LONG).collect();
        if chars.next().is_some() {
            short.push('…');
        }
        short
    }

    /// The parameters of the page's URL that `class` reads.
    pub fn parameters(&self, class: usize) -> Vec<Parameter> {
        let calls = self
            .calls
            .iter()
            .filter(|call| call.class == class && call.name == "get");
        let reads = calls.filter(|call| match &call.on {
            On::Parameters => true,
            On::Variable(var) => {
                let mut method = call.method;
                while let Some(at) = method {
                    let around = &self.methods[at];
                    if let Some((kind, _)) = around.params.iter().find(|(_, name)| name == var) {
                        return kind == "PageParameters";
                    }
                    method = around.outer;
                }
                false
            }
            On::This | On::Creation(_) | On::Other => false,
        });
        let parameters = reads.map(|call| {
            let (open, close) = call.parens;
            let name = self.text(open + 1).filter(|_| open + 2 == close);
            let converts = self.is(close + 1, '.') && self.is(close + 3, '(');
            Parameter {
                name: name.map(str::to_owned),
                place: call.place,
                converted: converts.then(|| self.word(close + 2)).flatten().map(str::to_owned),
                defaults: converts && self.pairs[close + 3] > close + 4,
            }
        });
        parameters.collect()
    }

    /// The pages the file mounts: the path of each, and its class.
    pub fn mounts(&self) -> Vec<(String, String)> {
        let calls = self.calls.iter().filter(|call| call.name == "mountPage");
        let mounts = calls.filter_map(|call| {
            let path = self.text(call.parens.0 + 1)?;
            Some((path.to_owned(), self.class_among(call.parens)?))
        });
        let home = self.methods.iter().filter(|method| method.name == "getHomePage");
        let home = home.filter_map(|method| Some(("/".to_owned(), method.names_class.clone()?)));
        home.chain(mounts).collect()
    }
}

/// Whether `name`, a method a component calls on itself, makes components, or changes nothing a page of Bails has.
fn makes_components(name: &str) -> bool {
    ADDS.contains(&name)
        || MARKS.contains(&name)
        || ["new", "create", "make", "build", "get", "init"]
            .iter()
            .any(|start| name.starts_with(start))
        || matches!(name, "super" | "this" | "onInitialize")
}

/// The part of a dotted name after its last dot.
pub fn last(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

fn tokens(source: &str) -> Result<Vec<Token>, Note> {
    let mut tokens = Vec::new();
    let mut place = Place { line: 1, column: 1 };
    let mut at = 0;
    while let Some(c) = source[at..].chars().next() {
        let rest = &source[at..];
        let start = place;
        let part = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        let (length, kind) = if c.is_whitespace() || c == '\u{feff}' {
            (c.len_utf8(), None)
        } else if rest.starts_with("//") {
            (rest.find('\n').unwrap_or(rest.len()), None)
        } else if let Some(comment) = rest.strip_prefix("/*") {
            let end = comment.find("*/");
            (
                end.ok_or_else(|| start.note("the comment is never closed: no `*/`"))? + 4,
                None,
            )
        } else if rest.starts_with("\"\"\"") {
            let end = quoted(rest, 3, "\"\"\"").ok_or_else(|| start.note("the block of text is never closed"))?;
            (end, Some(Kind::Quoted))
        } else if c == '"' || c == '\'' {
            let end = quoted(rest, 1, &rest[..1]).filter(|end| !rest[..*end].contains('\n'));
            let end = end.ok_or_else(|| start.note(format!("the {c} is never closed in its line")))?;
            (end, Some(if c == '"' { Kind::Text } else { Kind::Quoted }))
        } else if part(c) {
            (rest.find(|c| !part(c)).unwrap_or(rest.len()), Some(Kind::Word))
        } else {
            (c.len_utf8(), Some(Kind::Mark(c)))
        };
        if let Some(kind) = kind {
            tokens.push(Token {
                kind,
                start: at,
                end: at + length,
                place,
            });
        }
        for c in rest[..length].chars() {
            if c == '\n' {
                place = Place {
                    line: place.line + 1,
                    column: 1,
                };
            } else {
                place.column += 1;
            }
        }
        at += length;
    }
    Ok(tokens)
}

/// How long the text in quotes that `rest` starts with is, whose own text starts at `from` and which `quote` ends.
fn quoted(rest: &str, from: usize, quote: &str) -> Option<usize> {
    let mut escaped = false;
    for (at, c) in rest.char_indices().skip_while(|(at, _)| *at < from) {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if rest[at..].starts_with(quote) {
            return Some(at + quote.len());
        } else if c == '\n' && quote.len() == 1 {
            return None;
        }
    }
    None
}

/// The other bracket of each one's pair.
fn pairs(tokens: &[Token]) -> Result<Vec<usize>, Note> {
    let mut pairs = vec![0; tokens.len()];
    let mut open: Vec<(usize, char)> = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let Kind::Mark(mark) = token.kind else { continue };
        match mark {
            '(' | '[' | '{' => {
                if open.len() == MAX_DEPTH {
                    let message = format!("more than {MAX_DEPTH} brackets are open here, too many to be read");
                    return Err(token.place.note(message));
                }
                open.push((
                    at,
                    match mark {
                        '(' => ')',
                        '[' => ']',
                        _ => '}',
                    },
                ));
            }
            ')' | ']' | '}' => match open.pop() {
                Some((other, close)) if close == mark => {
                    pairs[at] = other;
                    pairs[other] = at;
                }
                _ => return Err(token.place.note(format!("this `{mark}` closes nothing"))),
            },
            _ => {}
        }
    }
    match open.pop() {
        Some((at, close)) => Err(tokens[at].place.note(format!("this is never closed: no `{close}`"))),
        None => Ok(pairs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: &str) -> File {
        File::read(source).unwrap_or_else(|note| panic!("{note:?}"))
    }

    /// The id of what `id` is added to; `-` is the class's own object, and `?` is not known.
    fn parent(file: &File, id: &str) -> String {
        let of = |id: &str| file.creations.iter().find(|c| c.id.as_deref() == Some(id)).unwrap();
        match of(id).parent {
            Parent::Root => "-".to_owned(),
            Parent::Unknown => "?".to_owned(),
            Parent::Under(at) => file.creations[at].id.clone().unwrap(),
        }
    }

    #[test]
    fn components_are_found_with_what_they_are_added_to() {
        let file = read(
            r#"package a; import b.C; import d.*;
            /* new Label("no") */ // new Label("no")
            @Rights({"x", "y"}) public abstract class Home<T extends List<T>> extends Base<T> {
                private final Form<Void> form = new Form<Void>("form") {
                    @Override protected void onSubmit() { target.add(list); }
                };
                private int count; static final String ID = "x"; @Bean Service service;
                public Home(final PageParameters parameters, Map<String, List<X>> all) {
                    super(parameters);
                    WebMarkupContainer list = new WebMarkupContainer("list");
                    add(list.setOutputMarkupId(true));
                    add(form, new Label("title", "a \" ) b"));
                    form.add(new TextField<String>("name").setRequired(true));
                    this.form.add(new Button("save"));
                    list.add(new ListView<Row>("rows", rows()) {
                        protected void populateItem(ListItem<Row> item) {
                            item.add(new Link<Void>("open") {
                                { add(new Label("text")); }
                                public void onClick() { item.add(new Label("late")); }
                            }.add(new Label("inner")));
                        }
                    });
                    add(made());
                    queue(new Label("queued"));
                }
                Component made() { return new Label("made"); }
                class Row extends Panel { Row() { add(new Label("deep")); } }
            }"#,
        );
        for (id, expected) in [
            ("form", "-"),
            ("title", "-"),
            ("name", "form"),
            ("save", "form"),
            ("rows", "list"),
            ("open", "rows"),
            ("text", "open"),
            ("inner", "open"),
            ("late", "rows"),
            ("made", "?"),
            ("queued", "?"),
            ("deep", "-"),
        ] {
            assert_eq!(parent(&file, id), expected, "{id}");
        }
        assert_eq!(file.imports, ["b.C", "d.*"]);
        assert_eq!(file.classes[0].extends.as_deref(), Some("Base"));
        assert_eq!(file.classes[0].annotations[0].0, "Rights");
        let fields: Vec<_> = file.fields.iter().map(|f| (f.kind.as_str(), f.name.as_str())).collect();
        assert_eq!(
            fields,
            [
                ("Form<Void>", "form"),
                ("int", "count"),
                ("String", "ID"),
                ("Service", "service")
            ]
        );
        assert!(file.fields[2].is_static && file.fields[3].annotated);
        let name = file.creations.iter().find(|c| c.id.as_deref() == Some("name")).unwrap();
        assert_eq!(name.arguments, ["String"]);
        assert_eq!(file.calls[name.calls[0]].name, "setRequired");
        let home = file.methods.iter().find(|method| method.name == "Home").unwrap();
        assert_eq!(home.more, None);
        assert_eq!(home.params[1], ("Map".to_owned(), "all".to_owned()));
    }

    #[test]
    fn a_constructor_that_does_more_says_where() {
        for (body, column) in [
            ("add(new Label(\"a\"));", None),
            ("if (closed) add(x);", Some(19)),
            ("service.count();", Some(27)),
            ("Order order = orders.find(1);", Some(40)),
            ("add(new Label(\"a\", () -> { return b.c(); }));", None),
        ] {
            let file = read(&format!("class A {{   A() {{ {body} }} }}"));
            assert_eq!(file.methods[0].more.map(|place| place.column), column, "{body}");
        }
    }

    #[test]
    fn the_parameters_of_the_url() {
        let file = read(
            r#"class A { A(PageParameters p, Map m) {
                p.get("id").toLong(); p.get("page").toInt(1); p.get(NAME); m.get("no"); getPageParameters().get("q");
            } }"#,
        );
        let read = file.parameters(0);
        let read: Vec<_> = read
            .iter()
            .map(|p| (p.name.as_deref(), p.converted.as_deref(), p.defaults))
            .collect();
        assert_eq!(
            read,
            [
                (Some("id"), Some("toLong"), false),
                (Some("page"), Some("toInt"), true),
                (None, None, false),
                (Some("q"), None, false),
            ]
        );
    }

    #[test]
    fn what_is_no_java_is_a_note_with_its_place() {
        for (source, line, column, message) in [
            ("class A {\n  void a( {\n}", 3, 1, "never closed"),
            ("class A { ) }", 1, 11, "closes nothing"),
            ("class A { /* }", 1, 11, "never closed"),
            ("class A { String a = \"b; }\n", 1, 22, "never closed in its line"),
            ("\"\"\" a", 1, 1, "never closed"),
        ] {
            let note = File::read(source).unwrap_err();
            assert!(note.message.contains(message), "{note:?}");
            if message != "never closed" || line == 1 {
                assert_eq!((note.line, note.column), (line, column), "{note:?}");
            }
        }
        assert!(
            File::read(&"(".repeat(100_000))
                .unwrap_err()
                .message
                .contains("too many")
        );
        assert!(
            File::read(&" ".repeat(MAX_SIZE + 1))
                .unwrap_err()
                .message
                .contains("too many")
        );
    }

    /// Pieces of Java put together in every order do no harm, and large files take no long time.
    #[test]
    fn hostile_files_are_read_or_refused() {
        let pieces = [
            "class", "new", "A", "<", ">", "(", ")", "{", "}", ".", ",", ";", "=", "@", "\"a\"", "add", "get", "record",
        ];
        for a in pieces {
            for b in pieces {
                for c in pieces {
                    for around in ["", "class B {", "class B { void c(D e) {"] {
                        let end = "}".repeat(around.matches('{').count());
                        let _ = File::read(&format!("{around} {a} {b} {c} {a} {end}"));
                    }
                }
            }
        }
        let start = std::time::Instant::now();
        for piece in [
            "new A<",
            "a.add(b).",
            "add(new A(\"b\"));",
            "b = new A(\"b\"); add(b); b.add(b);",
            "@A(b) ",
            "new A(\"b\") {} ",
            "class A ",
            "b(c, ",
        ] {
            let _ = File::read(&format!(
                "class A {{ A() {{ {} }} }}",
                piece.repeat(MAX_SIZE / 2 / piece.len())
            ));
        }
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    }
}
