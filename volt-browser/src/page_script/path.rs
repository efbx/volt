use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use serde::ser::SerializeSeq;
use serde::{Serialize, Serializer};

use crate::By;

/// The steps that lead to an element, each holding the ones before it, so that descriptions
/// built from one another share them.
#[derive(Debug)]
pub(crate) struct ElementPath {
    /// The steps before this one.
    pub(crate) previous: Option<Arc<ElementPath>>,
    /// The last step.
    pub(crate) step: Step,
}

impl ElementPath {
    /// The words an error uses for the element `path` leads to, or for no element at all.
    pub(crate) fn describe(path: Option<&Self>) -> String {
        path.map_or_else(|| "the page".to_owned(), ToString::to_string)
    }

    /// How many steps there are.
    fn len(&self) -> usize {
        1 + self.previous.as_deref().map_or(0, Self::len)
    }

    /// Writes the steps into `steps`, the first one first.
    fn write<S: SerializeSeq>(&self, steps: &mut S) -> Result<(), S::Error> {
        if let Some(previous) = &self.previous {
            previous.write(steps)?;
        }
        steps.serialize_element(&self.step)
    }
}

impl Serialize for ElementPath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut steps = serializer.serialize_seq(Some(self.len()))?;
        self.write(&mut steps)?;
        steps.end()
    }
}

impl fmt::Display for ElementPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(previous) = &self.previous {
            write!(f, "{previous} > ")?;
        }
        self.step.fmt(f)
    }
}

/// One step on the way to an element, named as the page script knows it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Step {
    /// What a search finds inside the matches so far.
    Find(By),
    /// The element that has the focus.
    Focused,
    /// The match at a place.
    Nth(usize),
    /// The first match.
    First,
    /// The last match.
    Last,
    /// The matches whose text contains this.
    WithText(Cow<'static, str>),
    /// The matches whose text does not contain this.
    WithoutText(Cow<'static, str>),
    /// The matches with something a search finds inside.
    Having(By),
    /// The matches with nothing a search finds inside.
    NotHaving(By),
    /// The visible matches.
    Visible,
    /// The matches together with those of another description.
    #[serde(serialize_with = "ElementPath::serialize")]
    Or(Arc<ElementPath>),
    /// The parents of the matches.
    Parent,
    /// The nearest ancestors a search finds.
    Closest(By),
    /// The documents inside matching frames.
    Frame,
    /// The shadow roots of the matches.
    Shadow,
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Find(by) => by.fmt(f),
            Self::Focused => f.write_str("the focused element"),
            Self::Nth(index) => write!(f, "nth {index}"),
            Self::First => f.write_str("first"),
            Self::Last => f.write_str("last"),
            Self::WithText(text) => write!(f, "with text {text:?}"),
            Self::WithoutText(text) => write!(f, "without text {text:?}"),
            Self::Having(by) => write!(f, "having {by}"),
            Self::NotHaving(by) => write!(f, "not having {by}"),
            Self::Visible => f.write_str("visible"),
            Self::Or(other) => write!(f, "or ({other})"),
            Self::Parent => f.write_str("parent"),
            Self::Closest(by) => write!(f, "closest {by}"),
            Self::Frame => f.write_str("frame"),
            Self::Shadow => f.write_str("shadow"),
        }
    }
}
