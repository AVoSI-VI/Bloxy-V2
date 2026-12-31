const KNOWN_TOKENS: &[&str] = &[
    "ext_ublock",
    "ext_ubol",
    "ext_devbuild",
    "env_brave",
    "env_chromium",
    "env_edge",
    "env_firefox",
    "env_legacy",
    "env_mobile",
    "env_mv3",
    "env_safari",
    "cap_html_filtering",
    "cap_ipaddress",
    "cap_user_stylesheet",
    "false",
    "ext_abp",
    "adguard",
    "adguard_app_android",
    "adguard_app_cli",
    "adguard_app_ios",
    "adguard_app_mac",
    "adguard_app_windows",
    "adguard_ext_android_cb",
    "adguard_ext_chromium",
    "adguard_ext_chromium_mv3",
    "adguard_ext_edge",
    "adguard_ext_firefox",
    "adguard_ext_opera",
    "adguard_ext_safari",
];

/// Which known `!#if` tokens are true. Phase 17 builds one table per browser
/// profile; this phase uses a single Chromium-desktop table.
#[derive(Debug, Clone)]
pub struct TokenTable {
    truth: &'static [&'static str],
}

impl TokenTable {
    pub fn phase9() -> Self {
        Self {
            truth: &["ext_ublock", "env_chromium"],
        }
    }

    /// `Some(true/false)` for a known token, `None` when the token is unknown.
    /// Unknown `cap_*` tokens are handled by the expression evaluator as false.
    pub fn is_true(&self, token: &str) -> Option<bool> {
        if !KNOWN_TOKENS.contains(&token) {
            return None;
        }
        Some(self.truth.contains(&token))
    }
}

pub struct PreprocessResult {
    pub text: String,
    pub unknown_tokens: Vec<String>,
    pub lines_removed: usize,
}

enum Directive<'a> {
    If(&'a str),
    Else,
    Endif,
}

fn directive(line: &str) -> Option<Directive<'_>> {
    let rest = line.strip_prefix("!#")?;
    for (name, kind) in [("if", 0), ("else", 1), ("endif", 2)] {
        if let Some(tail) = rest.strip_prefix(name) {
            let boundary = tail
                .chars()
                .next()
                .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
            if boundary {
                return Some(match kind {
                    0 => Directive::If(tail.trim()),
                    1 => Directive::Else,
                    _ => Directive::Endif,
                });
            }
        }
    }
    None
}

fn line_body(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

fn evaluate(
    expression: &str,
    tokens: &TokenTable,
    unknown_tokens: &mut Vec<String>,
) -> Option<bool> {
    let mut expression = expression.trim();
    if expression.len() >= 2 && expression.starts_with('(') && expression.ends_with(')') {
        expression = expression[1..expression.len() - 1].trim();
    }

    let mut result = false;
    let mut have_operand = false;
    let mut operator = "";
    let mut unknown = false;

    for raw in expression.split_whitespace() {
        if raw == "&&" || raw == "||" {
            operator = raw;
            continue;
        }
        let (negated, token) = match raw.strip_prefix('!') {
            Some(token) => (true, token),
            None => (false, raw),
        };
        let value = match tokens.is_true(token) {
            Some(value) => Some(value),
            None if token.starts_with("cap_") => Some(false),
            None => {
                unknown = true;
                if !unknown_tokens.iter().any(|seen| seen == token) {
                    unknown_tokens.push(token.to_owned());
                }
                None
            }
        };

        if let Some(mut value) = value {
            if negated {
                value = !value;
            }
            if !have_operand {
                result = value;
                have_operand = true;
            } else {
                result = match operator {
                    "&&" => result && value,
                    "||" => result || value,
                    _ => value,
                };
            }
        }
    }

    if unknown || !have_operand {
        None
    } else {
        Some(result)
    }
}

struct Block {
    parent_active: bool,
    condition: Option<bool>,
    in_else: bool,
}

pub fn preprocess(text: &str, tokens: &TokenTable) -> PreprocessResult {
    let mut output = String::with_capacity(text.len());
    let mut unknown_tokens = Vec::new();
    let mut stack = Vec::new();
    let mut active = true;
    let mut lines_removed = 0;

    for line in text.split_inclusive('\n') {
        match directive(line_body(line)) {
            Some(Directive::If(expression)) => {
                let condition = evaluate(expression, tokens, &mut unknown_tokens);
                let parent_active = active;
                stack.push(Block {
                    parent_active,
                    condition,
                    in_else: false,
                });
                active = parent_active && condition != Some(false);
            }
            Some(Directive::Else) => {
                if let Some(block) = stack.last_mut() {
                    block.in_else = !block.in_else;
                    let branch_active = match block.condition {
                        Some(condition) if block.in_else => !condition,
                        Some(condition) => condition,
                        None => true,
                    };
                    active = block.parent_active && branch_active;
                }
            }
            Some(Directive::Endif) => {
                if let Some(block) = stack.pop() {
                    active = block.parent_active;
                }
            }
            None if active => {
                output.push_str(line);
                continue;
            }
            None => {}
        }
        lines_removed += 1;
    }

    PreprocessResult {
        text: output,
        unknown_tokens,
        lines_removed,
    }
}

#[cfg(test)]
#[path = "preprocess_tests.rs"]
mod tests;
