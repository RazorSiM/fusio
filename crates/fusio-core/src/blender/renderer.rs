//! The renderers that Blender can use, and what is different with each.

/// What renders, inside Blender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renderer {
    /// Blender's own.
    Cycles {
        /// Render on the processor, and leave the graphics card alone.
        cpu: bool,
    },
    /// `OctaneRender`. It needs its add-on, turned on in Blender, its server, running, and a
    /// graphics card.
    Octane,
}

impl Renderer {
    /// What tells the one from the other. How Cycles renders does not count.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Cycles { .. } => "cycles",
            Self::Octane => "octane",
        }
    }

    /// The name of its script in `backends/blender/`, and the script.
    pub(super) fn script(self) -> (&'static str, &'static str) {
        match self {
            Self::Cycles { .. } => (
                "fusio_cycles.py",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../backends/blender/fusio_cycles.py"
                )),
            ),
            Self::Octane => (
                "fusio_octane.py",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../backends/blender/fusio_octane.py"
                )),
            ),
        }
    }

    /// The oldest Blender that its script runs in.
    pub(super) fn oldest_blender(self) -> &'static str {
        match self {
            Self::Cycles { .. } => "5.3",
            Self::Octane => "5.0",
        }
    }

    /// The options that Blender starts with. Cycles does without the user's own settings, so that
    /// it renders the same everywhere. Octane's add-on is turned on in them.
    pub(super) fn startup(self) -> &'static [&'static str] {
        match self {
            Self::Cycles { .. } => &["--factory-startup"],
            Self::Octane => &[],
        }
    }

    /// The options of its script that go with every command.
    pub(super) fn options(self) -> &'static [&'static str] {
        match self {
            Self::Cycles { cpu: true } => &["--cpu"],
            Self::Cycles { cpu: false } | Self::Octane => &[],
        }
    }

    /// The name of a keyset's `.blend` file.
    pub(super) fn blend(self, slug: &str) -> String {
        match self {
            Self::Cycles { .. } => format!("{slug}.blend"),
            Self::Octane => format!("{slug}-octane.blend"),
        }
    }

    /// What has to be beside that file for it to work.
    pub(super) fn beside_blend(self, slug: &str) -> Option<String> {
        match self {
            Self::Cycles { .. } => None,
            Self::Octane => Some(format!("{slug}-octane-legends.png")),
        }
    }

    /// What its script calls the report on the colours, next to the `.blend` file.
    #[must_use]
    pub fn colour_report(self) -> &'static str {
        match self {
            Self::Cycles { .. } => "colour-report.txt",
            Self::Octane => "colour-report-octane.txt",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Renderer; 2] = [Renderer::Cycles { cpu: false }, Renderer::Octane];

    #[test]
    fn the_advice_names_the_blender_that_the_script_asks_for() {
        for renderer in ALL {
            let version = renderer.oldest_blender().replace('.', ", ");
            let line = format!("\nOLDEST_BLENDER = ({version})\n");
            assert!(renderer.script().1.contains(&line), "{renderer:?}");
        }
    }

    #[test]
    fn the_scripts_name_their_files_as_expected_here() {
        for renderer in ALL {
            let (name, script) = renderer.script();
            let slug = "{manifest['slug']}";
            let files = [Some(renderer.blend(slug)), renderer.beside_blend(slug)];
            for file in files.into_iter().flatten() {
                assert!(script.contains(&format!("f\"{file}\"")), "{name}: {file}");
            }
            let report = format!("\"{}\"", renderer.colour_report());
            assert!(script.contains(&report), "{name}: {report}");
        }
    }
}
