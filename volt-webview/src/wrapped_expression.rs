use serde_json::Value;

use crate::WebviewError;

/// The JavaScript a page evaluates for a caller's expression: a call that hands the expression's
/// value to the page's `JSON.stringify` and gives back the text only when it is a string, so that
/// a webview only ever hands back a string or `null`, whatever the page did to its own objects.
/// `WKWebView` would otherwise hand wry a value JSON cannot hold, such as a `Date` or `NaN`, which
/// wry's conversion throws on inside the program.
pub(crate) struct WrappedExpression;

impl WrappedExpression {
    /// The script before the expression: the function that keeps only string text, taking the
    /// expression's value as its argument so that its own names never hide the page's.
    pub(crate) const START_SCRIPT: &str = concat!(include_str!("serialize_value.js"), "((\n");
    /// The script after the expression; its line break first ends a trailing `//` comment.
    pub(crate) const END_SCRIPT: &str = "\n))";

    /// Returns `expression`, without its trailing white space and one trailing `;`, wrapped so
    /// that the page hands back its value as JSON text.
    pub(crate) fn wrap(expression: &str) -> String {
        let expression = Self::without_semicolon(expression);
        [Self::START_SCRIPT, expression, Self::END_SCRIPT].concat()
    }

    /// Reads what the webview handed back for a wrapped expression: nothing or `null` for
    /// `undefined`, a function, a value JSON cannot hold and an expression that throws, all of
    /// which give [`Value::Null`], otherwise the value's JSON text as a JSON string.
    pub(crate) fn parse_result(json: &str) -> Result<Value, WebviewError> {
        let text = Self::parse_string(json)?;
        text.map_or(Ok(Value::Null), |text| Ok(serde_json::from_str(&text)?))
    }

    /// Reads what the webview handed back for a script that gives a string: nothing or `null` for
    /// a script that gave none, otherwise the JSON string.
    pub(crate) fn parse_string(json: &str) -> Result<Option<String>, WebviewError> {
        if json.is_empty() {
            return Ok(None);
        }
        Ok(serde_json::from_str(json)?)
    }

    /// Returns `expression` without its trailing white space and one trailing `;`, which would
    /// end the expression inside the call.
    fn without_semicolon(expression: &str) -> &str {
        let expression = expression.trim_end();
        expression.strip_suffix(';').unwrap_or(expression)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::WrappedExpression;
    use crate::WebviewError;

    #[test]
    fn an_expression_is_wrapped_on_lines_of_its_own() {
        assert_eq!(
            WrappedExpression::wrap("document.title // the title"),
            concat!(
                include_str!("serialize_value.js"),
                "((\ndocument.title // the title\n))"
            )
        );
    }

    #[test]
    fn one_trailing_semicolon_and_trailing_white_space_are_left_out() {
        assert_eq!(
            WrappedExpression::wrap("document.title; \n"),
            WrappedExpression::wrap("document.title")
        );
        assert!(WrappedExpression::wrap("a;;").contains("\na;\n"));
    }

    #[test]
    fn nothing_and_null_are_null() {
        for json in ["", "null"] {
            assert_eq!(WrappedExpression::parse_result(json).unwrap(), Value::Null);
        }
    }

    #[test]
    fn the_json_text_inside_the_string_is_the_value() {
        assert_eq!(WrappedExpression::parse_result(r#""2""#).unwrap(), 2);
        assert_eq!(
            WrappedExpression::parse_result(r#""{\"title\":\"volt\"}""#).unwrap(),
            json!({"title": "volt"})
        );
        assert_eq!(WrappedExpression::parse_result(r#""true""#).unwrap(), true);
    }

    #[test]
    fn a_result_that_is_not_json_text_fails() {
        for json in ["2", r#""{""#, "{"] {
            let result = WrappedExpression::parse_result(json);
            assert!(matches!(result, Err(WebviewError::Json(_))), "{json}");
        }
    }
}
