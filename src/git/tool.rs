//! The built-in Git tools. Each place that handles them by name reads this table.
use crate::runtime::Capability;

macro_rules! git_tools {
    ($($tool:ident => $name:literal, $command:literal, $capability:ident;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum GitTool {
            $($tool),+
        }

        impl GitTool {
            pub(crate) const ALL: &'static [Self] = &[$(Self::$tool),+];

            pub(crate) fn name(self) -> &'static str {
                match self {
                    $(Self::$tool => $name),+
                }
            }

            /// The command that the record of a task shows.
            pub(crate) fn command(self) -> &'static str {
                match self {
                    $(Self::$tool => $command),+
                }
            }

            pub(crate) fn capability(self) -> Capability {
                match self {
                    $(Self::$tool => Capability::$capability),+
                }
            }
        }
    };
}

git_tools! {
    Status => "git_status", "git status", ReadFile;
    Diff => "git_diff", "git diff", ReadFile;
    Log => "git_log", "git log", ReadFile;
    Show => "git_show", "git show", ReadFile;
    Output => "git_output", "git_output", ReadFile;
    Add => "git_add", "git add", GitAdd;
    Commit => "git_commit", "git commit", GitCommit;
}

impl GitTool {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|tool| tool.name() == name)
    }

    /// A change to the repository needs a decision for each call.
    pub(crate) fn changes_repository(name: &str) -> bool {
        Self::from_name(name).is_some_and(|tool| tool.capability() != Capability::ReadFile)
    }

    pub(crate) fn reads_repository(name: &str) -> bool {
        Self::from_name(name).is_some_and(|tool| tool.capability() == Capability::ReadFile)
    }
}
