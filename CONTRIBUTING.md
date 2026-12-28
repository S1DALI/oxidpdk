# Contributing to oxidpdk

Thanks for your interest! The project is young, so the best first step is to
open an issue describing what you want to change before writing a large patch.

## Code of conduct

This project follows the
[Rust Code of Conduct](https://www.rust-lang.org/policies/code-of-conduct).

## Before opening a pull request

Run these three commands. CI runs them too.

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

## Rules for `unsafe` code

- Every `unsafe` block has a `// SAFETY:` comment just above it, explaining why
  the invariants required by the call hold at that point.
- Every `unsafe fn` has a `# Safety` section in its documentation listing what
  the caller must guarantee.
- A safe function must never be able to cause undefined behavior, whatever its
  inputs. If you find a way, it is a bug: please report it (see
  [SECURITY.md](SECURITY.md)).

## License header

New source files start with:

```rust
// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
```

## Translate the website

Each language of [oxidpdk.dev](https://oxidpdk.dev) is one file in
`site/locales`. To add one, you only add a file:

1. Copy `site/locales/en.toml` to a file named after your
   [language code](https://www.w3.org/International/questions/qa-choosing-language-tags),
   in lower case, for example `es.toml` or `pt-br.toml`.
2. Set `language` to the language's own name, such as `"Español"`, and translate
   the texts. Keep the HTML tags as they are. You can leave out texts that you
   have not translated: the page shows them in English.
3. Build the site with Python 3.11 or newer, then look at your page, for example
   at <http://localhost:8000/es/>:

   ```sh
   python3 site/build.py
   python3 -m http.server --directory site/dist
   ```

The language menu and the links for search engines update themselves.

When you change the meaning of an English text, update the other languages too,
or delete that text from their files so that the page shows it in English.
Languages written from right to left need work on the layout first: please open
an issue.

## Sign your commits (DCO)

Every commit must be signed off:

```sh
git commit -s
```

This adds a `Signed-off-by: Your Name <your@email>` line. By adding it, you
certify the [Developer Certificate of Origin](https://developercertificate.org/):
you wrote the change, or otherwise have the right to submit it under the
project's license.

Unless you explicitly state otherwise, your contribution is licensed under
`MIT OR Apache-2.0 OR BSD-3-Clause`, like the rest of the project.

## Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org/): `type(scope): summary`,
for example `feat(port): add RxQueue::recv` or `fix(error): keep errno positive`.
Sign off every commit with `git commit -s`.
