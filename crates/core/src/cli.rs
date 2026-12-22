//! What every Root Cause binary does with `--help` and `--version`: print
//! to standard output and leave with success, before doing anything else.

/// What a command line asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parsed<T> {
    /// Run with these arguments.
    Run(T),
    /// Print this text and stop: the help, or the version.
    Print(String),
}

impl<T> Parsed<T> {
    /// The arguments to run with, if the line asked for a run.
    pub fn run(self) -> Option<T> {
        match self {
            Self::Run(args) => Some(args),
            Self::Print(_) => None,
        }
    }
}

/// The version line every binary prints: its name and the workspace
/// version, like `root-cause 0.1.0`.
pub fn version_line(name: &str) -> String {
    format!("{name} {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_line_is_the_name_and_the_workspace_version() {
        assert_eq!(
            version_line("root-cause"),
            format!("root-cause {}", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(Parsed::Run(3).run(), Some(3));
        assert_eq!(Parsed::<u8>::Print("x".into()).run(), None);
    }
}
