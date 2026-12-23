use antlua_core::{EditOp, EditResult, ParseDiagnostic};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EditError {
    #[error("edit range {start}..{end} is out of bounds for source length {len}")]
    OutOfBounds {
        start: usize,
        end: usize,
        len: usize,
    },
    #[error("edit range {start}..{end} does not fall on UTF-8 char boundaries")]
    InvalidUtf8Boundary { start: usize, end: usize },
    #[error("overlapping edits at {a_start}..{a_end} and {b_start}..{b_end}")]
    Overlap {
        a_start: usize,
        a_end: usize,
        b_start: usize,
        b_end: usize,
    },
}

#[derive(Debug, Clone)]
struct NormalizedEdit {
    start: usize,
    end: usize,
    text: String,
    order: usize,
}

/// Validate and apply a set of source-range edits, returning patched text and unified diff.
pub fn apply_edits(
    source: &str,
    ops: &[EditOp],
    file_label: &str,
) -> Result<EditResult, EditError> {
    apply_edits_with_validator(
        source,
        ops,
        file_label,
        None::<fn(&str) -> Vec<ParseDiagnostic>>,
    )
}

/// Validate and apply edits, optionally re-parsing the patched output to confirm syntax validity.
pub fn apply_edits_with_validator<F>(
    source: &str,
    ops: &[EditOp],
    file_label: &str,
    reparse_validator: Option<F>,
) -> Result<EditResult, EditError>
where
    F: FnOnce(&str) -> Vec<ParseDiagnostic>,
{
    let len = source.len();
    let mut normalized = Vec::with_capacity(ops.len());

    for (order, op) in ops.iter().enumerate() {
        let (start, end, text) = match op {
            EditOp::Replace {
                start_byte,
                end_byte,
                text,
                ..
            } => (*start_byte as usize, *end_byte as usize, text.clone()),
            EditOp::InsertBefore {
                byte_offset, text, ..
            }
            | EditOp::InsertAfter {
                byte_offset, text, ..
            } => (*byte_offset as usize, *byte_offset as usize, text.clone()),
            EditOp::Delete {
                start_byte,
                end_byte,
                ..
            } => (*start_byte as usize, *end_byte as usize, String::new()),
        };

        if start > end || end > len {
            return Err(EditError::OutOfBounds { start, end, len });
        }
        if !source.is_char_boundary(start) || !source.is_char_boundary(end) {
            return Err(EditError::InvalidUtf8Boundary { start, end });
        }

        normalized.push(NormalizedEdit {
            start,
            end,
            text,
            order,
        });
    }

    normalized.sort_by(|a, b| {
        a.start
            .cmp(&b.start)
            .then(a.end.cmp(&b.end))
            .then(a.order.cmp(&b.order))
    });

    // Reject overlapping non-empty edits.
    for pair in normalized.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if a.end > b.start {
            return Err(EditError::Overlap {
                a_start: a.start,
                a_end: a.end,
                b_start: b.start,
                b_end: b.end,
            });
        }
    }

    // Apply from end to start so earlier byte offsets remain exact.
    let mut patched = source.to_string();
    for edit in normalized.iter().rev() {
        patched.replace_range(edit.start..edit.end, &edit.text);
    }

    let changed = patched != source;
    let diff = if changed {
        unified_diff(source, &patched, file_label)
    } else {
        String::new()
    };

    let (reparse_ok, reparse_diagnostics) = if let Some(validate) = reparse_validator {
        let diags = validate(&patched);
        let ok = !diags
            .iter()
            .any(|d| d.severity == antlua_core::Severity::Error);
        (Some(ok), diags)
    } else {
        (None, Vec::new())
    };

    Ok(EditResult {
        patched,
        diff,
        applied_count: normalized.len(),
        changed,
        reparse_ok,
        reparse_diagnostics,
    })
}

/// Minimal pure-Rust unified diff generator (LCS line diff with 3 lines of context).
#[must_use]
pub fn unified_diff(old: &str, new: &str, file_label: &str) -> String {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();

    let n = old_lines.len();
    let m = new_lines.len();

    // DP LCS table for modest files; fallback to full-replace hunk for huge inputs.
    if n.saturating_mul(m) > 2_000_000 {
        let mut out = format!("--- a/{file_label}\n+++ b/{file_label}\n@@ -1,{n} +1,{m} @@\n");
        for l in old_lines {
            out.push('-');
            out.push_str(l);
            out.push('\n');
        }
        for l in new_lines {
            out.push('+');
            out.push_str(l);
            out.push('\n');
        }
        return out;
    }

    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if old_lines[i] == new_lines[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    #[derive(Clone, Copy)]
    enum DiffLine<'a> {
        Context(&'a str),
        Remove(&'a str),
        Add(&'a str),
    }

    let mut ops = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if old_lines[i] == new_lines[j] {
            ops.push(DiffLine::Context(old_lines[i]));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            ops.push(DiffLine::Remove(old_lines[i]));
            i += 1;
        } else {
            ops.push(DiffLine::Add(new_lines[j]));
            j += 1;
        }
    }
    while i < n {
        ops.push(DiffLine::Remove(old_lines[i]));
        i += 1;
    }
    while j < m {
        ops.push(DiffLine::Add(new_lines[j]));
        j += 1;
    }

    let mut out = format!("--- a/{file_label}\n+++ b/{file_label}\n");
    let ctx = 3usize;
    let mut idx = 0usize;
    let mut old_line_no = 1usize;
    let mut new_line_no = 1usize;

    while idx < ops.len() {
        if matches!(ops[idx], DiffLine::Context(_)) {
            old_line_no += 1;
            new_line_no += 1;
            idx += 1;
            continue;
        }
        let hunk_start = idx.saturating_sub(ctx);
        let mut hunk_end = idx;
        let mut trailing_ctx = 0usize;
        while hunk_end < ops.len() {
            if matches!(ops[hunk_end], DiffLine::Context(_)) {
                trailing_ctx += 1;
                if trailing_ctx > ctx * 2 {
                    hunk_end -= ctx;
                    break;
                }
            } else {
                trailing_ctx = 0;
            }
            hunk_end += 1;
        }

        let ctx_before = idx - hunk_start;
        let hunk_old_start = old_line_no.saturating_sub(ctx_before);
        let hunk_new_start = new_line_no.saturating_sub(ctx_before);

        let mut old_count = 0usize;
        let mut new_count = 0usize;
        let mut body = String::new();
        for &dl in &ops[hunk_start..hunk_end] {
            match dl {
                DiffLine::Context(s) => {
                    old_count += 1;
                    new_count += 1;
                    body.push(' ');
                    body.push_str(s);
                    body.push('\n');
                }
                DiffLine::Remove(s) => {
                    old_count += 1;
                    body.push('-');
                    body.push_str(s);
                    body.push('\n');
                }
                DiffLine::Add(s) => {
                    new_count += 1;
                    body.push('+');
                    body.push_str(s);
                    body.push('\n');
                }
            }
        }
        out.push_str(&format!(
            "@@ -{hunk_old_start},{old_count} +{hunk_new_start},{new_count} @@\n{body}"
        ));

        while idx < hunk_end {
            match ops[idx] {
                DiffLine::Context(_) => {
                    old_line_no += 1;
                    new_line_no += 1;
                }
                DiffLine::Remove(_) => old_line_no += 1,
                DiffLine::Add(_) => new_line_no += 1,
            }
            idx += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_non_overlapping_edits_and_emits_diff() {
        let src = "foo(a, b)\nbar(c, d)\n";
        let ops = vec![
            EditOp::Replace {
                start_byte: 0,
                end_byte: 3,
                text: "baz".to_string(),
                label: None,
            },
            EditOp::InsertBefore {
                byte_offset: 10,
                text: "// comment\n".to_string(),
                label: None,
            },
        ];
        let res = apply_edits(src, &ops, "sample.js").unwrap();
        assert_eq!(res.patched, "baz(a, b)\n// comment\nbar(c, d)\n");
        assert!(res.changed);
        assert!(res.diff.contains("-foo(a, b)"));
        assert!(res.diff.contains("+baz(a, b)"));
    }

    #[test]
    fn rejects_overlapping_edits() {
        let src = "abcdef";
        let ops = vec![
            EditOp::Replace {
                start_byte: 1,
                end_byte: 4,
                text: "X".to_string(),
                label: None,
            },
            EditOp::Replace {
                start_byte: 3,
                end_byte: 5,
                text: "Y".to_string(),
                label: None,
            },
        ];
        assert!(matches!(
            apply_edits(src, &ops, "test"),
            Err(EditError::Overlap { .. })
        ));
    }
}
