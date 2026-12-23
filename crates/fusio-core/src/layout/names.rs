//! Names that no two caps or seats share.

use std::collections::HashSet;

/// What stands for the kit in the name of a cap that a placement made up.
const MADE_UP: &str = "fill";

/// Gives names out, each once: the second `base.Shift` is `base.Shift.2`.
///
/// ```
/// use fusio_core::layout::names::Names;
///
/// let mut names = Names::default();
/// assert_eq!(names.cap(Some("base"), "Shift"), "base.Shift");
/// assert_eq!(names.cap(Some("base"), "Shift"), "base.Shift.2");
/// assert_eq!(names.cap(None, "Shift"), "fill.Shift");
/// ```
#[derive(Debug, Clone, Default)]
pub struct Names(HashSet<String>);

impl Names {
    /// The name of a cap: that of its kit's file, `None` if a placement made it up, and its legend.
    pub fn cap(&mut self, kit: Option<&str>, legend: &str) -> String {
        self.unique(&format!("{}.{legend}", kit.unwrap_or(MADE_UP)))
    }

    /// This name, or the next one like it that nothing has.
    pub fn unique(&mut self, name: &str) -> String {
        let numbered = (2..).map(|n| format!("{name}.{n}"));
        let mut free = std::iter::once(name.to_owned())
            .chain(numbered)
            .filter(|name| !self.0.contains(name));
        let name = free.next().unwrap_or_default();
        self.0.insert(name.clone());
        name
    }
}
