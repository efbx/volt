mod answer;
mod command;
mod path;
#[cfg(test)]
mod tests;

pub(crate) use answer::{Answer, WaitReason};
pub(crate) use command::{CallerScript, Command, CommandName};
pub(crate) use path::{ElementPath, Step};

/// The page script: the JavaScript every command runs in the page. It takes one command and gives
/// one answer. It is sent with each call, so a navigation cannot lose it. It keeps two things on
/// the window: the answers of promises until they are taken, and a mark on the document a
/// reload or a step through the history starts from.
///
/// It is kept as one file per topic, in `javascript`. The build script joins them into one function
/// and takes out the white space. Every file sees the function's two parameters: `command`, and
/// `callerFunction` with the caller's JavaScript.
pub(crate) const PAGE_SCRIPT: &str = include_str!(concat!(env!("OUT_DIR"), "/page_script.js"));
