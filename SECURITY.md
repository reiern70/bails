# Security

How to report a security problem in Bails, and how one is handled from the report to the release that corrects it.

## Supported versions

A correction goes into the newest version published on [crates.io](https://crates.io/crates/bails), for all the crates,
which are released together. Before 1.0 no older version gets one: update to the newest, whose entry in the
[changelog](CHANGELOG.md) says what to do.

## Report a problem

**Report it in private:** [open a report](https://github.com/reiern70/bails/security/advisories/new), or press *Report a
vulnerability* on the repository's *Security* tab. Only the maintainers and you see it.

Do not open an issue, a pull request or a discussion about it, as everyone reads those. If GitHub offers you no private
report, open an issue that says only that you have one to make, without a word of what it is.

A good report says:

- the crate, its version, the server (Axum, Actix Web, Poem, Rocket, Salvo) and the stores;
- what an attacker can do, and what they need for it: no account, an account, a certain setting of the application;
- the steps, or the smallest program that shows it;
- what you ran, and what you only read in the code.

You get an answer in the report, you see the correction before it is published, and the advisory names you, unless you ask
it not to.

### What is a security problem

What lets somebody do what the application, set up as the documentation says, does not allow: read or change what is
another user's, run a script in another user's page, pass for another user or address, get past an access rule or a
limit, or stop the server with few requests.

These are the application's part, and no problem of Bails by themselves, though a document that hides one is:

- limiting how many requests an address may send, which the proxy in front of a public site does
  ([Limit the requests of an address](docs/deploying.md#limit-the-requests-of-an-address));
- a proxy that passes on the forwarded headers a browser sent;
- the markup an application writes unescaped, and the rights it gives its users;
- what `Mode::Development` shows.

## How a problem is handled

These are the steps for whoever works on Bails, a person or an assistant, and whoever found the problem: a user, a
review, or a scan.

1. **A draft advisory, at once.** One for each problem, on the *Security* tab, with the crates and versions affected, what
   an attacker needs and gets, how it was reproduced, where it is in the code, and what to do until it is corrected. It
   takes the place of the issue every other change starts with. Until the advisory is published, nothing public tells of
   the problem: no issue, comment, branch, commit, pull request or log of CI.
2. **Prove it.** Run it on `main` and on the newest version published. What was only read in the code is written down as
   that. Then give it a severity:

   | Severity | For example | When |
   |---|---|---|
   | Critical, high | without an account, or with any account: other users' data, another user's session, code on the server | a release for it alone, as soon as it is ready; every other release waits |
   | Medium | the same, but it takes a certain setting or another user's click; a limit got past; service refused to others with many requests | the next release, which is not made without it |
   | Low | little is gained, or much is needed | the next release, when it is ready |

3. **Correct it in private.** On a local branch that is not pushed, or in the private fork the advisory offers. The
   correction comes with a test that fails without it. Look for the same mistake elsewhere: the other adapters, the
   other stores, the widgets, and the code Crudifier writes, which applications have to generate again.
4. **Run the checks by hand.** GitHub Actions does not run in an advisory's private fork, so run all those of
   [CONTRIBUTING.md](CONTRIBUTING.md#how-a-change-is-made) before the correction goes to `main`.
5. **Its line in the changelog**, under *Security*: what was possible, who is affected, and the "To do" of an application.
   No steps to repeat it. It names the advisory where other lines name their issue.
6. **Publish it all on one day.** A correction on `main` shows the problem to whoever reads it. So merge it when the
   release is ready, publish the crates, and then the advisory, with the version that corrects it. Ask GitHub for a CVE
   there, and report it to the [RustSec database](https://github.com/rustsec/advisory-db), so that `cargo audit` tells
   those who have the old version.
7. **Afterwards**, open ordinary issues for what is left, such as a wider change that would rule the mistake out.

A problem of a dependency that is public already goes the ordinary way, with an issue and a pull request.

## Before each release

- `cargo audit` on `Cargo.lock`, `bench/Cargo.lock` and the lock of the application Crudifier writes
  (`crates/bails-crudifier/tests/snapshots/shop/Cargo.lock`), and `npm audit` in `client/` and `widgets/`.
- No draft advisory of medium severity or above is open without its correction in the release.
- What changed since the last release in the parts below was read once more with an attacker's eyes: sessions, cookies and
  tokens (`session`, `state`, `app/security.rs`), addresses and hosts behind a proxy (`https`), uploads
  (`app/multipart.rs`, `form/files.rs`), the access rules, the cleaning of rich texts, and what Crudifier writes.
