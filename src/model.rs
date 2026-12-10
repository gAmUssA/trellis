//! Bean values as trellis sees them. Unknown enum values from beans are kept
//! verbatim in an `Other` variant so a newer beans never blanks the board.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Draft,
    Todo,
    InProgress,
    Completed,
    Scrapped,
    Other(String),
}

impl Status {
    pub fn parse(s: &str) -> Self {
        match s {
            "draft" => Self::Draft,
            "todo" => Self::Todo,
            "in-progress" => Self::InProgress,
            "completed" => Self::Completed,
            "scrapped" => Self::Scrapped,
            other => Self::Other(other.to_string()),
        }
    }

    /// Completed and scrapped beans no longer block anything.
    pub fn is_closed(&self) -> bool {
        matches!(self, Self::Completed | Self::Scrapped)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Milestone,
    Epic,
    Feature,
    Bug,
    Task,
    Other(String),
}

impl Kind {
    pub fn parse(s: &str) -> Self {
        match s {
            "milestone" => Self::Milestone,
            "epic" => Self::Epic,
            "feature" => Self::Feature,
            "bug" => Self::Bug,
            "task" => Self::Task,
            other => Self::Other(other.to_string()),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Milestone => "milestone",
            Self::Epic => "epic",
            Self::Feature => "feature",
            Self::Bug => "bug",
            Self::Task => "task",
            Self::Other(s) => s,
        }
    }

    /// Single-width glyph for the card; unknown types share the task dot.
    pub fn glyph(&self) -> &'static str {
        match self {
            Self::Milestone => "◆",
            Self::Epic => "◇",
            Self::Feature => "✦",
            Self::Bug => "✖",
            Self::Task | Self::Other(_) => "•",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Priority {
    Critical,
    High,
    Normal,
    Low,
    Deferred,
    Other(String),
}

impl Priority {
    pub fn parse(s: &str) -> Self {
        match s {
            "critical" => Self::Critical,
            "high" => Self::High,
            "normal" => Self::Normal,
            "low" => Self::Low,
            "deferred" => Self::Deferred,
            other => Self::Other(other.to_string()),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Critical => "critical",
            Self::High => "high",
            Self::Normal => "normal",
            Self::Low => "low",
            Self::Deferred => "deferred",
            Self::Other(s) => s,
        }
    }

    /// Sort rank, most urgent first. Unknown priorities sort with normal.
    pub fn rank(&self) -> u8 {
        match self {
            Self::Critical => 0,
            Self::High => 1,
            Self::Normal | Self::Other(_) => 2,
            Self::Low => 3,
            Self::Deferred => 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bean {
    pub id: String,
    pub title: String,
    pub status: Status,
    pub kind: Kind,
    pub priority: Priority,
    pub tags: Vec<String>,
    pub parent_id: Option<String>,
    pub blocked_by: Vec<String>,
    /// Seconds since the Unix epoch, UTC.
    pub created_at: i64,
    /// Seconds since the Unix epoch, UTC.
    pub updated_at: i64,
    pub etag: String,
    /// Markdown body as beans stores it.
    pub body: String,
    /// Checked and total task-list items in `body`.
    pub checklist: (usize, usize),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values_parse_and_unknown_ones_are_kept() {
        assert_eq!(Status::parse("in-progress"), Status::InProgress);
        assert_eq!(Status::parse("parked"), Status::Other("parked".into()));
        assert_eq!(Kind::parse("bug").glyph(), "✖");
        assert_eq!(Kind::parse("chore").label(), "chore");
        assert_eq!(Kind::parse("chore").glyph(), "•");
        assert_eq!(Priority::parse("someday").label(), "someday");
    }

    #[test]
    fn priority_ranks_put_critical_first_and_deferred_last() {
        let mut p: Vec<Priority> = ["low", "someday", "deferred", "critical", "high", "normal"]
            .iter()
            .map(|s| Priority::parse(s))
            .collect();
        p.sort_by_key(Priority::rank);
        let labels: Vec<&str> = p.iter().map(Priority::label).collect();
        assert_eq!(labels, ["critical", "high", "someday", "normal", "low", "deferred"]);
    }

    #[test]
    fn only_completed_and_scrapped_are_closed() {
        assert!(Status::Completed.is_closed());
        assert!(Status::Scrapped.is_closed());
        assert!(!Status::Todo.is_closed());
        assert!(!Status::Other("parked".into()).is_closed());
    }
}
