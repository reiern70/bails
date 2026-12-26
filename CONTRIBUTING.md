# Contributing to Bails

Thank you for helping. This file holds the rules every change follows: the project's two own rules, how things are
named, how Wicket's interfaces and classes become Rust, and how a change goes from an issue to `main`. Everything
written for the project is in English: code, comments, documents, issues, commit messages and pull requests.

## The two rules

### The client is plain JavaScript

The JavaScript client (`client/`) is written in TypeScript and built into plain JavaScript, with no library at run
time: no jQuery, no framework, nothing else the page has to load. Its `package.json` has development dependencies only,
for the types, the tests and the build.

Why: the client is small and is all a page needs, an application serves it itself, and it runs under a strict Content
Security Policy, with no inline script and no `eval`. A library would add weight, a version to keep up with, and code
that Bails does not control in every page. Use what the browser has (`fetch`, `EventSource`, `WebSocket`, the DOM).

### Nothing is ported from Wicket

Bails takes Wicket's ideas, not its code. No Java and no JavaScript of Apache Wicket is copied, translated or adapted,
nor its documentation's text: a behavior Wicket has is written again, from what it does, in Bails' own terms and
design. Read Wicket to learn what users expect, then close it and write Bails.

Wicket's public names may be kept where users of Wicket would look for them, and where they read as plain English: the
client's topics have Wicket's names and strings (`/ajax/call/success`), and `AjaxRequestListener` is named after
`AjaxRequestTarget.IListener`. "Wicket" itself is never part of a Bails name: no type, function, module, crate, file,
CSS class, data attribute, event or JavaScript global is called after it. It is a trademark of the Apache Software
Foundation, and Bails is not an Apache project. Docs may say "as in Wicket", or "after Wicket's `ListView`", to help a
reader who knows it.

Why: copyright and trademark. Wicket and Bails are both licensed under the Apache License 2.0, but code ported from
Wicket would be a work derived from it: it would have to carry Wicket's copyright and NOTICE, and mark every change,
and Bails' own code would no longer be its authors' alone. And Bails stands on its own: it keeps a page's state, not a serialized tree of
components, so the same behavior often needs another design, which porting would hide. Bails stays familiar to Wicket
developers through its ideas and names, and the [guide for them](docs/for-wicket-developers.md) maps one to the other.

## Naming

Bails follows Rust's [API guidelines](https://rust-lang.github.io/api-guidelines/naming.html), C-CASE among them:

- Types and traits in `UpperCamelCase`, functions, methods, modules and crates in `snake_case`, constants in
  `SCREAMING_SNAKE_CASE`. An acronym is one word: `EventUrls`, not `EventURLs`.
- No `I` prefix on traits. A trait is named for what it does or what it is: `Validator`, `Convert`, `Component`,
  `Page`, `DataProvider`, `StateStore`, `AjaxRequestListener`. Wicket's `IValidator` is `Validator` in Bails, its
  `IModel` is `Model`.
- No `Impl` suffix on structs. An implementation is named for how it differs from the others: `MemoryStore`,
  `SealedStore`, `CachedStore`, `MemoryCrud`, `DisplayChoices`.
- An extension trait, which adds methods to every type of another trait through a blanket implementation, ends in
  `Ext`: `ComponentExt` (`.visible_when(…)`, `.on(…)`), `RouterExt`, `NotifyExt`, `TableTextsExt`.
- A name from Wicket is kept only where it reads as plain English in Rust and means the same thing: `Page`, `Panel`,
  `Form`, `ListView`, `RepeatingView`, `DataTable`, `FeedbackPanel`. Where Wicket's name says how Wicket does it, the
  Bails name says what it is: `DataPage` for a page whose data is loaded for each request, not
  `LoadableDetachableModel`. The tables of [the guide](docs/for-wicket-developers.md#at-a-glance) and of
  [the Ajax protocol](docs/ajax-protocol.md) carry the mapping from Wicket's names to Bails'.

## Wicket's interfaces and classes in Rust

Rust has traits and no inheritance, so each of Wicket's ways to extend the framework has a Rust form:

- **An interface is a trait.** `IValidator<T>` is `Validator<T>`, `IDataProvider<T>` is `DataProvider`,
  `IChoiceRenderer<T>` is `ChoiceRenderer<T>`. A type the implementation fixes is an associated type (`Model::Value`,
  `DataProvider::Row`, `Resource::Params`); a type the caller chooses is a generic parameter (`Validator<T>`).
- **An abstract class with template methods is a trait with default methods.** `Component<S>` requires only
  `render`; `is_visible`, `is_enabled`, `child`, `head` and the rest have defaults, which a component overrides when
  it needs to. `AjaxRequestListener` has defaults for both of its methods.
- **A subclass that overrides a method is a struct that implements the trait, or a closure.** A column of one's own
  is a struct that implements `Column<S, R>`. An anonymous subclass with `onClick()` is a closure given to the
  component, `Link::new(|state, cx| …)`, and an overridden `isVisible()` is `.visible_when(…)`. Where a trait has one
  method, a closure implements it: any `Fn(&S) -> T` is a `Model`, any `Fn(&T) -> Result<(), ValidationError>` a
  `Validator`. One part of a ready-made panel is replaced with its `with_<id>` method.
- **A method every component inherits is a method of an extension trait.** What Wicket's `Component` class gives all
  its subclasses, Bails gives every `Component<S>` through `ComponentExt<S>`, implemented for all of them.
- **A class mounted by its type is a trait with associated functions.** `mountPage("/", HomePage.class)` is
  `.mount::<Home>("/")`: a `Page` builds its components with `Page::build`, and a `Resource` answers with
  `Resource::respond`, neither of which takes `self`.
- **Generics where the type is known, `dyn Trait` only where it is not.** A panel's children are typed fields of its
  struct, and a function that makes a component returns `impl Component<S>`. `Box<dyn …>` is for lists whose items
  have different types: the children of a `RepeatingView`, the validators of a field, the columns of a table, the
  component tree a page builds.
- **What `Serializable` was for, `serde` does, on the state only.** Components are not serialized; a page's `State`
  and the application's `SessionData` derive `Serialize` and `Deserialize`.
- Traits whose values the application shares between requests and threads require `Send + Sync`, and `'static` when
  the application keeps them.

[Bails for Wicket developers](docs/for-wicket-developers.md#wickets-interfaces-and-bails-traits) lists Wicket's
common interfaces with the trait each one is in Bails, or the issue that will bring it.

## How a change is made

1. **An issue first.** Every change starts in an issue of [reiern70/bails](https://github.com/reiern70/bails/issues)
   that says why and what. A gap found on the way, such as something Wicket has and Bails does not, gets an issue of
   its own, and the guide's [list of what is missing](docs/for-wicket-developers.md#what-is-still-missing) links it.
   **A security problem is the exception:** it starts in a private advisory, and nothing public tells of it before the
   release that corrects it. [SECURITY.md](SECURITY.md) says how.
2. **A branch in a worktree.** The branch is `issue-<number>-<topic>`, such as `issue-192-contributing`, made from
   `origin/main` in a worktree of its own, never in the main checkout:

   ```sh
   git fetch origin main
   git worktree add -b issue-192-contributing worktrees/issue-192-contributing origin/main
   ```

3. **The change, its tests and its documents.** Code comes with its tests: unit and documentation tests, the
   headless tester's for pages, the client's tests for the client, and the browser tests where the browser is
   involved. A test that sees what `tracing` logs sets its subscriber with `capture::set_default`
   (`crates/bails/tests/capture/mod.rs`), not with `tracing::subscriber::set_default` alone, or it misses, now and
   then, what another test logs first at the same place (#365). A change users see updates what describes it: the
   crate's documentation, the
   [README](README.md)'s status, the [guide](docs/for-wicket-developers.md), the
   [Ajax protocol](docs/ajax-protocol.md) when the protocol changes, the examples, and its line in
   [CHANGELOG.md](CHANGELOG.md) under the version not yet released, with the issue's number. The shared interfaces
   (`Component` and its render context, `ComponentPath`, `Model` and `Lens`, `StateStore`, `Page` and `DataPage`,
   `DataProvider`, the application's service and the Ajax protocol) change only in a pull request of their own.
4. **The checks.** CI runs them all on every pull request (`.github/workflows/ci.yml`); run those your change touches
   before you push:

   ```sh
   cargo fmt --all --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
   # The minimum supported Rust version, without the crates that need a later one (the job `msrv` lists them).
   cargo +1.88 build --workspace --exclude … --all-targets --locked
   cargo +1.94 build -p bails-sqlx -p bails-crudifier --all-targets --locked
   cargo test -p bails-sqlx --features sqlite,postgres,mysql --locked
   BAILS_REDIS_URL=redis://127.0.0.1:6379 cargo test -p bails-redis --locked -- --include-ignored
   (cd client && npm ci && npm run check && npm test)              # npm run build after a change to its sources
   node widgets/scripts/build.mjs --check                           # node widgets/scripts/build.mjs after a change to widgets/src
   (cd widgets && npm ci && npm run check && npm test)
   cargo test -p bails-browser-tests --locked -- --ignored          # needs Chrome or Chromium
   mdbook build && scripts/check-book.py                            # after a change to docs/; mdBook 0.5.4
   ```

   A new page of `docs/` goes into `docs/SUMMARY.md` as well, and one with Rust into `examples/guide`, which compiles it.

   The [README](README.md#crates) says what each needs, and how to test the stores on PostgreSQL, MySQL, MariaDB and
   Redis in Docker.
5. **A pull request.** Its title is the house's: one sentence that says what now works, from the user's side, ending
   with the issue's number, as `A FileField takes one file and a FilesField several, … (#177)`. The commit messages
   are written the same way. Its description starts with `Closes #<number>.` (or `Part 1 of #<number>`, with what
   the next parts bring), then says what now works and how, and anything a reviewer should know.
6. **Merged on green.** Once every CI job passes, the pull request is merged with a merge commit
   (`gh pr merge <number> --merge`). If `main` moved meanwhile, rebase the branch on it and let CI run again. After the
   merge, delete the worktree and the branch, local and remote.

Commit messages and pull requests carry no attribution trailers of tools or AI assistants: no `Co-Authored-By` of an
assistant, no "Generated with". The person who opens the pull request is its author and answers for it.

## Before a release

CI runs no benchmark, and a change that makes a request many times slower passes every test: the presence hooks of
#766 and #782 made a click on a row of the big page 18 times dearer, and nothing noticed until #821 (#842, #844). Two
checks catch such a change.

- **Counts, on every pull request.** A test that counts work instead of timing it holds on any machine, so CI runs it:
  how often a request builds a page's rows, for instance (`crates/bails/tests/hook_walks.rs`, #842). A fix of a
  slowdown brings such a test.
- **The benchmark against the last release, before each release.** On the machine its baseline was written on:

  ```sh
  bench/run.sh regress
  ```

  measures the flows of the big page with one user, and the click on a row of a 25-row page with 16 users on 8 cores,
  where a contended lock shows (#821). It compares each flow's server CPU time per request, and the cheap click's
  throughput, with `bench/baseline.json`, and fails, naming the flow and by how much, when one is worse by more than
  a quarter (`TOLERANCE=0.25`): `git bisect` with this step finds the commit. CPU time per request depends little on
  what else the machine runs, so the check holds on a machine that is not idle. A flow found better says so:
  `bench/run.sh baseline` writes the new numbers, committed with the change that made them. A baseline of another
  machine is not compared; write one on this machine from the last release's commit with `bench/run.sh baseline`,
  then come back. It needs Rust alone, not the Java and Maven of Wicket's side; the
  [benchmarks](docs/benchmarks.md#running-it-again) say more.

The security checks of a release are in [SECURITY.md](SECURITY.md#before-each-release).

## Questions

Something unclear, or a rule that gets in the way? Open an issue; it is the place to ask.
