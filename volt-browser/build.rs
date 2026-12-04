//! Joins the files of the page script into one function and takes out the white space, which would
//! travel to the page with every command.

use std::env;
use std::error;
use std::fs::{self, File};
use std::path::Path;

use minifier::js;

/// The folder of the page script's files.
const FOLDER: &str = "src/page_script/javascript";
/// The page script's files, in the order they are joined. Only `command.js` has to come last,
/// because it joins the tables of the others.
const FILES: [&str; 22] = [
    "answer.js",
    "promise.js",
    "dom.js",
    "text.js",
    "find.js",
    "path.js",
    "readiness.js",
    "event.js",
    "pointer.js",
    "focus.js",
    "edit.js",
    "keys.js",
    "form.js",
    "caller_script.js",
    "document.js",
    "navigation.js",
    "storage.js",
    "caches.js",
    "read.js",
    "wait.js",
    "act.js",
    "command.js",
];

fn main() -> Result<(), Box<dyn error::Error>> {
    println!("cargo::rerun-if-changed={FOLDER}");
    let mut script = String::from("(function (command, callerFunction) {\n");
    for file in FILES {
        script.push_str(&fs::read_to_string(Path::new(FOLDER).join(file))?);
    }
    script.push_str("return answerCommand();\n})\n");
    let joined = Path::new(&env::var("OUT_DIR")?).join("page_script.js");
    js::minify(&script)?.write(File::create(joined)?)?;
    Ok(())
}
