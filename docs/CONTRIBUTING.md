# Working on Fusio

[Architecture](architecture.md) shows how the code is organised and how to add a profile, an icon or
a legend. [Design decisions](decisions.md) says why things are as they are. The
[glossary](glossary.md) has the words to use.

## Setup

The project uses [devenv](https://devenv.sh), which brings Rust, CMake and all other tools. Enter the
environment with `devenv shell`, or put `devenv shell --` before a command.

[Install](install.md) has the way without devenv, and the optional programs.

## Checks

These have to pass before a change is done:

```sh
devenv shell -- cargo test
devenv shell -- cargo clippy --all-targets -- -D warnings
devenv shell -- cargo fmt --check
```

After a change in `backends/blender/`, also run the check of the script. It takes a few seconds:

```sh
blender -b --factory-startup --python-exit-code 1 -P backends/blender/check_blender.py
```

When touching Octane (`fusio_octane.py` or `fusio_common.py`), also run the Octane check with
`OctaneServer` active:

```sh
blender -b --python-exit-code 1 -P backends/blender/check_octane.py
```

After a change of a type in `crates/fusio-core/src/schema.rs`, write the schemas again:

```sh
devenv shell -- cargo run -- schema --write schema
```

## Tests

| Where | What |
| --- | --- |
| next to the code | small parts |
| `crates/fusio-core/tests/` | the library, with real projects and files |
| `crates/fusio-cli/tests/` | the program: arguments, answers, exit codes |
| `crates/fusio-cli/tests/docs.rs` | these documents |
| `crates/fusio-studio/tests/` | the Studio's engine, without a window |
| `crates/fusio-core/tests/golden/` | numbers that must not change by accident |

Golden files hold the measures of every standard cap, legend and icon, and of one example board's
body. If a test says that one has changed, find out why first. Change the file only if the new number
is what you wanted, and say so in the change. A test never does that by itself.

No test needs Blender: those of `fusio blender` put a small stand-in on the `PATH`.

Fusio Studio has checks of its own, because its window takes a while to build:

```sh
devenv shell -- cargo test -p fusio-studio -p fusio-ui
devenv shell -- cargo clippy -p fusio-studio -p fusio-ui --all-targets -- -D warnings
```

Those of the window click and type in it, and need neither a screen nor a graphics card. They cannot
say how it feels: use what you have changed by hand as well.

## Documents

Each fact has one place, and other documents link to it. Tests check that

- links and their anchors exist,
- `json` blocks named after a file are a valid project,
- commands have arguments that `fusio` takes, and those of the README and of [Your first
  keyset](getting-started.md) really work,
- [Command line](cli.md) has every command and option,
- every field of the JSON files is described somewhere,
- the examples of [The Rust library](library.md) compile.

Write short sentences and plain words. A new document also goes into the list of the README and into
the sidebar in `docs/.vitepress/config.mts`. One for users goes into `fusio guide` too: add it in
`crates/fusio-cli/src/commands/guide.rs` and to the list of [For AI agents](agents.md).

The website is these files, rendered by [VitePress](https://vitepress.dev). Look at it while you
write:

```sh
cd docs
devenv shell -- pnpm install
devenv shell -- pnpm dev
```

`pnpm build` writes the site to `docs/.vitepress/dist` and stops at a dead link. For a site in a
folder of its host, set `DOCS_BASE` to that folder, such as `/fusio/`.

The films of [Fusio Studio](studio.md) are in the release `films`, and the site gets them from there
when it is published. For a new cut, in the folder of the four files:

```sh
gh release upload films *.mp4 *.webm --clobber
sha256sum *.mp4 *.webm
```

The checksums go into `docs/films.sha256`. The site is not published while they differ.

Fusio makes the pictures in `docs/images/` itself, from the snippets of the documents, from
`examples/demo` and from the small keysets in `docs/images/source/`. After a change that shows, make
those again that show it:

```sh
devenv shell -- node docs/images/make.mjs steps coverage
```

`docs/images/make.mjs` says what else it can do. The last ones in it need Blender.

The logo is `docs/public/logo.svg`, and `logo-dark.svg` for dark pages. Its five letters are cut from
the side outlines of the caps of rows R1 to R5, so it slopes as a keyboard does.

## Commits and releases

Versions follow [Semantic Versioning](https://semver.org). A commit on `main` says what it means for
the next one, as a [Conventional Commit](https://www.conventionalcommits.org):

| Commit | Next version after 0.1.0 | After 1.0.0 |
| --- | --- | --- |
| `fix: ...` | 0.1.1 | 1.0.1 |
| `feat: ...` | 0.2.0 | 1.1.0 |
| `feat!: ...`, or `BREAKING CHANGE:` at the end of the message | 0.2.0 | 2.0.0 |
| `docs:`, `test:`, `refactor:`, `ci:`, `chore:` | no release | no release |

What can break is all that others build on: the JSON files, the arguments and answers of the program,
the export and the Rust library.

A pull request becomes one commit on `main`: its title is the first line, and its description the rest.
So the title is a Conventional Commit, which the workflow Title checks, and `BREAKING CHANGE:` belongs
at the end of the description. If there is more for the changelog than the title says, add a paragraph
for each at the end, such as `fix: keep the last pixels of a preview`. These have no `!`: release-please
would miss them.

To make a release, merge the pull request called `chore(main): release ...`. The workflow Release
opens it and keeps it up to date with the version and `CHANGELOG.md`. After the merge it runs all the
checks, builds the programs, and publishes the release when both are done. If something fails, the
release stays a draft. Run the failed jobs again if the fault was GitHub's. If it is in the code,
delete the draft and release the fix as the next version. For another version, such as the step to
1.0.0, end the description of a pull request with `Release-As: 1.0.0`.

On that pull request, the checks wait until you approve them there, because a workflow opened it.
Once a month, Dependabot opens pull requests with updates. They make no release.

To only see whether the programs build, run the workflow Programs by hand. After a change of a
workflow, run `devenv shell -- actionlint`.

`flake.nix` builds what is in the repository, so it needs no change for a release. A new version of
`manifold3d` may want another version of the C++ library: then the build says so, and
`nix/package.nix` needs its number and hash. A new crate needs a licence that is in
`licences/about.toml`, or `licences/collect.sh` fails.

## What can go into the repository

- Code that is yours to give under the Apache License 2.0, with `SPDX-License-Identifier:
  Apache-2.0` at the top of scripts that are used on their own.
- Fonts under the SIL Open Font License 1.1 or the MIT License, whole, with the text of the licence
  next to them, a test in `crates/fusio-core/tests/assets.rs` and an entry in [NOTICE](../NOTICE).
- Original artwork and keyboards. No models of products, no names or colours of keysets that
  somebody sells.
- New dependencies need a free licence that goes with Apache 2.0.

[AGENTS.md](../AGENTS.md) has the same rules in short for AI agents.
