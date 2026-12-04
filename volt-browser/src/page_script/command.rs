use serde::Serialize;
use serde::ser::Error as _;

use super::{ElementPath, PAGE_SCRIPT};
use crate::{Error, Rect};

/// One command for the page script.
#[derive(Debug, Serialize)]
pub(crate) struct Command<'a, A: ?Sized> {
    /// What to do.
    pub(crate) name: CommandName,
    /// The element to do it to, for a command that has one.
    pub(crate) path: Option<&'a ElementPath>,
    /// What the command needs to know.
    pub(crate) arg: &'a A,
    /// The caller's JavaScript, which follows the command in the script.
    #[serde(skip)]
    pub(crate) caller_script: CallerScript<'a>,
    /// The element's rect at the previous try, for a command that needs it to hold still.
    pub(crate) previous_rect: Option<Rect>,
    /// The number the page keeps a promise or a mark under.
    pub(crate) number: u64,
}

impl<'a, A: Serialize + ?Sized> Command<'a, A> {
    /// Returns the command `name` with `arg`, for no element and without a caller's script.
    pub(crate) fn new(name: CommandName, arg: &'a A) -> Self {
        Self {
            name,
            path: None,
            arg,
            caller_script: CallerScript::None,
            previous_rect: None,
            number: 0,
        }
    }

    /// Returns the script that runs the command in the page: the page script called with the
    /// command as JSON, and with the caller's JavaScript where there is some. Values only ever
    /// enter as JSON.
    pub(crate) fn script(&self) -> Result<String, Error> {
        let mut script = Vec::with_capacity(PAGE_SCRIPT.len() + 256);
        script.extend_from_slice(PAGE_SCRIPT.as_bytes());
        script.push(b'(');
        serde_json::to_writer(&mut script, self)?;
        self.caller_script.write(&mut script);
        script.push(b')');
        String::from_utf8(script).map_err(|error| Error::Json(serde_json::Error::custom(error)))
    }
}

/// The caller's own JavaScript that goes with a command.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CallerScript<'a> {
    /// The command needs none.
    None,
    /// A function.
    Function(&'a str),
    /// An expression, evaluated when the command runs.
    Expression(&'a str),
}

impl CallerScript<'_> {
    /// Writes the caller's JavaScript into `script` as the function after the command, on lines
    /// of its own.
    fn write(self, script: &mut Vec<u8>) {
        match self {
            Self::None => {}
            Self::Function(function) => {
                script.extend_from_slice(b",(\n");
                script.extend_from_slice(function.as_bytes());
                script.extend_from_slice(b"\n)");
            }
            Self::Expression(expression) => {
                script.extend_from_slice(b",function(){return (\n");
                script.extend_from_slice(Self::without_semicolon(expression).as_bytes());
                script.extend_from_slice(b"\n)}");
            }
        }
    }

    /// Returns `expression` without its trailing white space and one trailing `;`, which would
    /// end the expression inside the function that returns it.
    pub(super) fn without_semicolon(expression: &str) -> &str {
        let expression = expression.trim_end();
        expression.strip_suffix(';').unwrap_or(expression)
    }
}

/// The name of a command, which says what the page script does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CommandName {
    /// Hands over the answer of a promise an earlier command left pending.
    TakePromiseAnswer,
    /// Evaluates the caller's expression.
    Evaluate,
    /// Calls the caller's function, with the element first when the command has one.
    Call,
    /// Waits until the caller's function returns something true.
    WaitUntil,
    /// The page's URL.
    Url,
    /// The page's title.
    Title,
    /// The page's HTML.
    Html,
    /// The page's user agent.
    UserAgent,
    /// Marks the document, to see later whether the page has moved on from it.
    MarkDocument,
    /// Waits until the page has loaded another document than the marked one, or another URL in it.
    WaitForNavigation,
    /// Waits until the document has reached a load state.
    WaitForLoad,
    /// Waits until the page's URL fits.
    WaitForUrl,
    /// Moves to the place a URL names where that place is in the document the page is on, and
    /// tells whether it was.
    MoveToFragment,
    /// Reloads the page.
    Reload,
    /// Goes one page back in the history.
    Back,
    /// Goes one page forward in the history.
    Forward,
    /// Stops the load under way.
    Stop,
    /// Replaces the document with new HTML.
    ReplaceDocument,
    /// Reads one stored value.
    StorageGet,
    /// Stores one value.
    StorageSet,
    /// Removes one stored value.
    StorageRemove,
    /// Removes every stored value.
    StorageClear,
    /// Reads every stored pair.
    StorageEntries,
    /// The names of the page's caches.
    CacheNames,
    /// The URLs a cache holds responses for.
    CachedUrls,
    /// One cached response.
    CachedResponse,
    /// Removes a whole cache.
    DeleteCache,
    /// Removes one cached response.
    DeleteCachedResponse,
    /// Whether anything matches.
    Exists,
    /// How many elements match.
    Count,
    /// The visible text of every match.
    Texts,
    /// Whether the element is there and visible.
    IsVisible,
    /// Waits until the element is in a state.
    WaitForState,
    /// Waits until the element's visible text contains some text.
    WaitForText,
    /// The element's visible text.
    Text,
    /// The element's raw text.
    TextContent,
    /// The element's inner HTML.
    InnerHtml,
    /// The element's outer HTML.
    OuterHtml,
    /// One attribute.
    Attribute,
    /// One property.
    Property,
    /// A form field's value.
    Value,
    /// One computed style.
    Style,
    /// The element's rect: its place and size in the viewport.
    Rect,
    /// The element's tag name.
    Tag,
    /// Whether the element is enabled.
    IsEnabled,
    /// Whether the element can be edited.
    IsEditable,
    /// Whether a checkbox or radio button is checked.
    IsChecked,
    /// Whether an option is selected, or a checkbox or radio button checked.
    IsSelected,
    /// Whether the element has the focus.
    IsFocused,
    /// Clicks.
    Click,
    /// Sends the events of a pointer moving over the element.
    Hover,
    /// Gives the element the focus.
    Focus,
    /// Takes the focus from the element.
    Blur,
    /// Sets the whole value of a field.
    Fill,
    /// Types text key by key.
    TypeText,
    /// Presses one key.
    Press,
    /// Checks a checkbox or radio button, or unchecks a checkbox.
    SetChecked,
    /// Chooses options of a `<select>`.
    Select,
    /// Submits the element's form.
    Submit,
    /// Scrolls the element into view.
    ScrollIntoView,
    /// Scrolls the element's content to a place.
    ScrollTo,
    /// Scrolls the element's content by a distance.
    ScrollBy,
    /// Selects the element's text.
    SelectText,
    /// Sends an event to the element.
    Dispatch,
}
