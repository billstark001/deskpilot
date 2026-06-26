pub fn diagnose_starlark(text: &str) -> String {
    let mut diagnostics = Vec::new();
    let mut parens = 0_i32;
    let mut brackets = 0_i32;
    let mut braces = 0_i32;

    for (index, line) in text.lines().enumerate() {
        let line_no = index + 1;
        let trimmed = line.trim();

        if trimmed.starts_with("load(") && !trimmed.contains(".star") {
            diagnostics.push(format!(
                "line {line_no}: load() should reference a .star file inside the workspace"
            ));
        }

        if trimmed.starts_with("def ") && !trimmed.ends_with(':') {
            diagnostics.push(format!(
                "line {line_no}: function definitions should end with ':'"
            ));
        }

        if trimmed.starts_with("if ") && !trimmed.ends_with(':') {
            diagnostics.push(format!("line {line_no}: if statements should end with ':'"));
        }

        let code = line.split('#').next().unwrap_or_default();
        for ch in code.chars() {
            match ch {
                '(' => parens += 1,
                ')' => parens -= 1,
                '[' => brackets += 1,
                ']' => brackets -= 1,
                '{' => braces += 1,
                '}' => braces -= 1,
                _ => {}
            }
        }

        if parens < 0 || brackets < 0 || braces < 0 {
            diagnostics.push(format!("line {line_no}: closing delimiter has no opener"));
            parens = parens.max(0);
            brackets = brackets.max(0);
            braces = braces.max(0);
        }
    }

    if parens > 0 {
        diagnostics.push("unclosed '(' delimiter".to_string());
    }
    if brackets > 0 {
        diagnostics.push("unclosed '[' delimiter".to_string());
    }
    if braces > 0 {
        diagnostics.push("unclosed '{' delimiter".to_string());
    }

    if diagnostics.is_empty() {
        "No obvious Starlark issues found.".to_string()
    } else {
        diagnostics.join("\n")
    }
}

pub fn highlight_starlark(text: &str, dark: bool) -> String {
    let keywords = [
        "def", "if", "else", "elif", "for", "in", "load", "return", "True", "False", "None",
    ];
    let builtins = [
        "log",
        "wait_ms",
        "press",
        "key_down",
        "key_up",
        "move_abs",
        "move_rel",
        "click",
        "pixel_matches",
        "region_avg_matches",
        "template_match",
        "move_to_last_match_center",
        "workspace_path",
        "abort_requested",
    ];
    let colors = HighlightColors::new(dark);

    text.split('\n')
        .map(|line| {
            let mut out = String::new();
            let mut token = String::new();
            let mut in_string = false;
            let mut quote = '\0';

            for ch in line.chars() {
                if in_string {
                    token.push(ch);
                    if ch == quote {
                        push_colored(&mut out, &token, colors.string);
                        token.clear();
                        in_string = false;
                    }
                    continue;
                }

                if ch == '"' || ch == '\'' {
                    flush_token(&mut out, &mut token, &keywords, &builtins, colors);
                    token.push(ch);
                    in_string = true;
                    quote = ch;
                } else if ch == '#' {
                    flush_token(&mut out, &mut token, &keywords, &builtins, colors);
                    let comment = line
                        .split_once('#')
                        .map(|(_, c)| format!("#{c}"))
                        .unwrap_or_else(|| "#".to_string());
                    push_colored(&mut out, &comment, colors.comment);
                    break;
                } else if ch.is_alphanumeric() || ch == '_' {
                    token.push(ch);
                } else {
                    flush_token(&mut out, &mut token, &keywords, &builtins, colors);
                    push_escaped(&mut out, &ch.to_string());
                }
            }

            if in_string {
                push_colored(&mut out, &token, colors.string);
            } else {
                flush_token(&mut out, &mut token, &keywords, &builtins, colors);
            }

            if out.is_empty() {
                out.push_str("&nbsp;");
            }

            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Clone, Copy)]
struct HighlightColors {
    keyword: &'static str,
    api: &'static str,
    string: &'static str,
    comment: &'static str,
}

impl HighlightColors {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                keyword: "#ff7b72",
                api: "#79c0ff",
                string: "#a5d6ff",
                comment: "#8b949e",
            }
        } else {
            Self {
                keyword: "#9d174d",
                api: "#075985",
                string: "#166534",
                comment: "#64748b",
            }
        }
    }
}

fn flush_token(
    out: &mut String,
    token: &mut String,
    keywords: &[&str],
    builtins: &[&str],
    colors: HighlightColors,
) {
    if token.is_empty() {
        return;
    }

    if keywords.contains(&token.as_str()) {
        push_colored(out, token, colors.keyword);
    } else if builtins.contains(&token.as_str()) {
        push_colored(out, token, colors.api);
    } else {
        push_escaped(out, token);
    }
    token.clear();
}

fn push_colored(out: &mut String, text: &str, color: &str) {
    out.push_str("<font color=\"");
    out.push_str(color);
    out.push_str("\">");
    push_escaped(out, text);
    out.push_str("</font>");
}

fn push_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            ' ' => out.push_str("&nbsp;"),
            '\t' => out.push_str("&nbsp;&nbsp;&nbsp;&nbsp;"),
            _ => out.push(ch),
        }
    }
}
