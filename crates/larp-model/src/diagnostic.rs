//! Problems found while loading a game, with their location.

use std::ops::Range;

/// How bad a [`Diagnostic`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Probably a mistake, but the game can still be generated.
    Warning,
    /// The game cannot be generated until this is fixed.
    Error,
}

/// What kind of problem a [`Diagnostic`] is, so problems can be grouped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Topic {
    /// Actions that wait for each other, so none of them can happen.
    Cycle,
    /// Something the story needs comes from nowhere: no action gives it, or nobody has it.
    Missing,
    /// Things happen in the wrong order: needed before it exists, a floor used before it opens,
    /// a character acting after leaving the game.
    Causality,
    /// Items in the game that no action needs or uses.
    Unused,
    /// Player characters still being written: no actions, no decision of their own, parts of the
    /// sheet missing.
    Characters,
    /// Everything else: format, references, sheets, layout.
    #[default]
    Other,
}

impl Topic {
    /// Stable lowercase name, for the viewer.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Cycle => "cycle",
            Self::Missing => "missing",
            Self::Causality => "causality",
            Self::Unused => "unused",
            Self::Characters => "characters",
            Self::Other => "other",
        }
    }
}

/// One problem in a game folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Error or warning.
    pub severity: Severity,
    /// Path of the file, relative to the game folder, with `/` separators.
    pub file: String,
    /// Byte range in the file, when the problem has an exact location.
    pub span: Option<Range<usize>>,
    /// What is wrong.
    pub message: String,
    /// How to fix it, when there is an obvious fix.
    pub help: Option<String>,
    /// What kind of problem it is.
    pub topic: Topic,
}

impl Diagnostic {
    pub(crate) fn error(
        file: impl Into<String>,
        span: Option<Range<usize>>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Error,
            file: file.into(),
            span,
            message: message.into(),
            help: None,
            topic: Topic::Other,
        }
    }

    pub(crate) fn warning(
        file: impl Into<String>,
        span: Option<Range<usize>>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(file, span, message)
        }
    }

    pub(crate) fn about(mut self, topic: Topic) -> Self {
        self.topic = topic;
        self
    }

    pub(crate) fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
}
