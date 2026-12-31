# The Rust library

`fusio-core` does everything that the `fusio` program does. The program only reads arguments and
prints results. The crate is not on crates.io, so depend on it by its repository:

```toml
[dependencies]
fusio-core = { git = "https://github.com/RazorSiM/fusio" }
```

It builds a C++ library, see [Install](install.md#the-c-library). `cargo doc --open` in this
repository has the full documentation. From another language, use the program with
[`--json`](cli.md#for-scripts).

## Load a project

`Keyset::load` reads and checks everything. An error has all problems, not just the first:

```rust,no_run
use std::path::Path;

use fusio_core::kit::keyset::Keyset;

fn main() {
    match Keyset::load(Path::new("my-keyset")) {
        Ok(keyset) => println!("{} has {} keys", keyset.name, keyset.keys().count()),
        Err(problems) => {
            for problem in problems.diagnostics {
                println!("{} {}: {}", problem.file, problem.path, problem.message);
            }
        }
    }
}
```

What it returns is resolved: every key has its cap, its colours and its legend. Problems are
`Diagnostic`s with a file, a path, a [code](problems.md) and a message.

## Make a cap

```rust
use std::error::Error;

use fusio_core::mesh::{self, Detail, export::MeshFormat};
use fusio_core::profile::spec::CapSpec;

fn main() -> Result<(), Box<dyn Error>> {
    let cap: CapSpec = "cherry R3 2.25u".parse()?;
    let mesh = mesh::build(&cap.resolve(), Detail::Normal)?;
    let file = MeshFormat::Stl.encode(&cap.to_string(), cap.profile(), &mesh);
    println!("{cap} is {} wide, and {} bytes", cap.size(), file.len());
    Ok(())
}
```

`mesh::build_all` makes many caps on all processor cores.

## Draw previews

```rust,no_run
use std::path::Path;

use fusio_core::FusioError;
use fusio_core::files;
use fusio_core::kit::keyset::Keyset;
use fusio_core::preview::render2d::{Subject, draw};

fn main() -> Result<(), FusioError> {
    let keyset = Keyset::load(Path::new("my-keyset"))?;
    let kits: Vec<_> = keyset.kits.iter().map(Subject::Kit).collect();
    for preview in draw(&keyset, &kits)? {
        let file = format!("{}.svg", preview.name);
        files::save(Path::new(&file), preview.svg.as_bytes())?;
    }
    Ok(())
}
```

Nothing but `files` and the functions that say so writes to the disk. To resolve another colourway
use `Keyset::with_colourway`, and `preview::render2d::draw_many` draws individual and side-by-side
comparison pictures in one batch.

A program with a window has two more needs. `Keyset::load_draft` loads a project that is not finished:
with files that are only in memory yet, and as far as its problems let it. `draw_rgba` and
`draw_sprites` give pixels instead of files, of a whole picture or of each cap alone, so that a cap can
be moved without drawing it again.

```rust,no_run
use std::path::Path;

use fusio_core::FusioError;
use fusio_core::kit::keyset::{Keyset, MemoryFiles};
use fusio_core::preview::render2d::draw_sprites;

fn main() -> Result<(), FusioError> {
    let mut memory = MemoryFiles::default();
    memory.files.insert("kits/base.json".into(), "{}".into());
    let draft = Keyset::load_draft(Path::new("my-keyset"), &memory);
    println!("{} problems", draft.diagnostics.len());
    if let Some(keyset) = draft.keyset {
        let caps = draw_sprites(&keyset, 4.0)?;
        println!("{} keys share {} sprites", caps.keys.len(), caps.sprites.len());
    }
    Ok(())
}
```

## Check a keyboard

```rust,no_run
use std::path::Path;

use fusio_core::FusioError;
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place_with_stand_ins;
use fusio_core::schema::LayoutRef;

fn main() -> Result<(), FusioError> {
    let keyset = Keyset::load(Path::new("my-keyset"))?;
    let board = LayoutRef::Example(ExampleBoard::Hhkb7u);
    let layout = Layout::load(&board, keyset.rows())?;
    let coverage = Coverage::new(&place_with_stand_ins(&keyset, &layout, None));
    println!("{} seats have no cap", coverage.totals.missing);
    Ok(())
}
```

`place` in the same module gives out the caps for a picture, which only shows [what the layout
accepts](layouts.md#which-legends-could-fit).

`None` takes caps from all kits. With one of the keyset's placements, `place` follows its kits,
`swap` and `fill`.

A layout knows whether it has a [case](layouts.md#cases), and in which colour. `body` makes it, in
some milliseconds, and nothing of the above needs it:

```rust,no_run
use fusio_core::FusioError;
use fusio_core::layout::model::Layout;
use fusio_core::profile::ProfileId;

fn main() -> Result<(), FusioError> {
    let layout = Layout::load(&"layouts/board.json".parse().unwrap(), ProfileId::Cherry)?;
    match layout.body() {
        Some(body) => println!("the case has {} faces", body.mesh().faces.len()),
        None => println!("the caps are over the desk by themselves"),
    }
    Ok(())
}
```

## Export

```rust,no_run
use std::path::Path;

use fusio_core::FusioError;
use fusio_core::kit::keyset::Keyset;
use fusio_core::manifest::{Export, Target, Underside, fingerprint};

fn main() -> Result<(), FusioError> {
    let project = Path::new("my-keyset");
    let (target, underside) = (Target::All, Underside::Closed);
    let hash = fingerprint(project, target, underside)?;
    let keyset = Keyset::load(project)?;
    Export::new(&keyset, target, underside, hash)?.write(&project.join("build"))
}
```

Take the fingerprint before you load the keyset. If a file changes in between, the export then
counts as outdated, and not as one of the new version. [The export](export.md) describes the files.

## Render with Blender

A `Backend` runs Blender for a project, as `fusio blender` does, and says what happens as it goes.
`Cancel` stops it from another thread: Blender ends at once, `render` returns the error `cancelled`,
and the pictures that were done stay. `look` says which pictures are up to date without starting
Blender.

```rust,no_run
use std::path::Path;
use std::thread;
use std::time::Duration;

use fusio_core::FusioError;
use fusio_core::blender::{Backend, Cancel, Pictures, Renderer};
use fusio_core::manifest::Underside;
use fusio_core::preview::kitsheet::Quality;

fn main() -> Result<(), FusioError> {
    let cancel = Cancel::new();
    let backend = Backend {
        project: Path::new("my-keyset"),
        renderer: Renderer::Cycles { cpu: false },
        script: None,
        force: false,
        underside: Underside::Closed,
        blender: None, // the one on the PATH
        cancel: Some(&cancel),
    };
    let everything = Pictures { cameras: vec![], placements: vec![] };
    let done = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_secs(60));
            cancel.cancel();
        });
        backend.render(&everything, Quality::Preview, &mut |event| println!("{event:?}"))
    })?;
    println!("{} files are new", done.written.len());
    Ok(())
}
```

## Write files

The JSON files are Rust types in `schema`, and `KitBuilder` lays out a kit row by row:

```rust
use fusio_core::kit::kit::KitBuilder;
use fusio_core::profile::SculptRow;
use fusio_core::{FusioError, schema};

fn main() -> Result<(), FusioError> {
    let mut kit = KitBuilder::new("Arrows");
    kit.row(1.0, 0.0, SculptRow::R4, "mod").keys(["Up"]);
    kit.row(0.0, 1.0, SculptRow::R4, "mod")
        .keys(["Left", "Down", "Right"]);
    println!("{}", schema::write(&kit.build())?);
    Ok(())
}
```

## Other parts

| For | See |
| --- | --- |
| colour maths: linear light, CIE Lab, CIEDE2000 | `colour` |
| what the plastics and inks look like | `material` |
| importing KLE files | `kit::kle::Kle` |
| keyboards of QMK as layouts | `qmk::archive::Cache`, `qmk::board::Boards`, `qmk::import::layout` |
| what kits cover of many keyboards | `layout::survey::Survey`, `qmk::survey::Keyboards` |
| finished kit sheets, WebP and AVIF | `preview::kitsheet::KitSheets` |
| rendering with Blender | `blender::Backend` |

[Architecture](architecture.md) shows how the parts fit together.
