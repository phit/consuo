use std::collections::HashMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use consuo_core::{DmcLine, Stash, StashEntry, ThreadId, parse_hex_rgb};

#[derive(Debug, Clone)]
pub struct DmcHtmlRow {
    pub thread_id: ThreadId,
    pub name: String,
    pub rgb: Option<[u8; 3]>,
    pub color_card_column: u8,
    pub owned: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DmcHtmlImportReport {
    pub total_threads_parsed: usize,
    pub owned_threads_imported: usize,
    pub skipped_rows: usize,
}

/// Parses a Google Sheets HTML export of the 27-column DMC International Color Card (`DMC.html`).
pub fn parse_dmc_html(html: &str) -> Vec<DmcHtmlRow> {
    let style_colors = parse_css_background_colors(html);
    let Some(table_start) = html.find("<table") else {
        return Vec::new();
    };
    let table_html = &html[table_start..];
    let mut rows_out = Vec::new();

    for (row_idx, tr_body) in extract_tag_bodies(table_html, "tr").into_iter().enumerate() {
        // First 3 rows are spacer, "Column 1..27", and "Number | Name | Color | Owned" headers.
        if row_idx < 3 {
            continue;
        }
        let tds = extract_td_cells(tr_body);
        for group in 0..27usize {
            let base = 1 + group * 5;
            if base + 3 >= tds.len() {
                break;
            }
            let raw_num = strip_html_tags(tds[base].1).trim().to_string();
            let raw_name = strip_html_tags(tds[base + 1].1).trim().to_string();
            let color_attrs = tds[base + 2].0;
            let raw_owned = strip_html_tags(tds[base + 3].1).trim().to_string();

            if raw_num.is_empty() || raw_name.is_empty() || raw_num.eq_ignore_ascii_case("Number") {
                continue;
            }

            let col = (group + 1) as u8;
            let line = DmcLine::from_color_card_column(col);
            let code = raw_num.trim_end_matches('^').to_string();
            let rgb = extract_class_attr(color_attrs)
                .and_then(|cls| style_colors.get(cls))
                .copied();
            let owned = !raw_owned.is_empty() && !raw_owned.eq_ignore_ascii_case("Owned");

            rows_out.push(DmcHtmlRow {
                thread_id: ThreadId::dmc_line(line, code),
                name: raw_name,
                rgb,
                color_card_column: col,
                owned,
            });
        }
    }

    rows_out
}

/// Reads `DMC.html` from disk and imports every owned (`X`) entry into `stash`.
pub fn import_dmc_html_into_stash(path: &Path, stash: &mut Stash) -> Result<DmcHtmlImportReport> {
    let html = fs::read_to_string(path)
        .with_context(|| format!("failed to read DMC HTML file {}", path.display()))?;
    let parsed = parse_dmc_html(&html);
    let mut report = DmcHtmlImportReport {
        total_threads_parsed: parsed.len(),
        owned_threads_imported: 0,
        skipped_rows: 0,
    };

    for row in parsed {
        if row.owned {
            let existing_skeins = stash.full_skeins(&row.thread_id);
            let mut entry = stash
                .get(&row.thread_id)
                .cloned()
                .unwrap_or_else(|| StashEntry::new(row.thread_id.clone(), 0));
            if existing_skeins == 0 {
                entry.full_skeins = 1;
            }
            stash.set_entry(entry);
            report.owned_threads_imported += 1;
        }
    }

    Ok(report)
}

fn parse_css_background_colors(html: &str) -> HashMap<String, [u8; 3]> {
    let mut map = HashMap::new();
    let Some(style_start) = html.find("<style") else {
        return map;
    };
    let Some(style_end) = html[style_start..].find("</style>") else {
        return map;
    };
    let css = &html[style_start..style_start + style_end];
    let mut rest = css;
    while let Some(dot_pos) = rest.find(".s") {
        rest = &rest[dot_pos + 1..];
        let Some(brace_open) = rest.find('{') else {
            break;
        };
        let class_name = rest[..brace_open].trim();
        let Some(brace_close) = rest[brace_open..].find('}') else {
            break;
        };
        let rule_body = &rest[brace_open + 1..brace_open + brace_close];
        if class_name.starts_with('s') && class_name[1..].chars().all(|c| c.is_ascii_digit()) {
            if let Some(bg_pos) = rule_body.find("background-color:") {
                let val_start = bg_pos + "background-color:".len();
                let val = rule_body[val_start..]
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .trim();
                if let Some(rgb) = parse_hex_rgb(val) {
                    map.insert(class_name.to_string(), rgb);
                }
            }
        }
        rest = &rest[brace_open + brace_close + 1..];
    }
    map
}

fn extract_tag_bodies<'a>(html: &'a str, tag: &str) -> Vec<&'a str> {
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find(&open_pat) {
        let after_open = &rest[start + open_pat.len()..];
        let Some(gt) = after_open.find('>') else {
            break;
        };
        let body_start = &after_open[gt + 1..];
        let Some(end) = body_start.find(&close_pat) else {
            break;
        };
        out.push(&body_start[..end]);
        rest = &body_start[end + close_pat.len()..];
    }
    out
}

fn extract_td_cells<'a>(tr_body: &'a str) -> Vec<(&'a str, &'a str)> {
    let mut out = Vec::new();
    let mut rest = tr_body;
    while let Some(start) = rest.find("<td") {
        let after_open = &rest[start + 3..];
        let Some(gt) = after_open.find('>') else {
            break;
        };
        let attrs = &after_open[..gt];
        let body_start = &after_open[gt + 1..];
        let Some(end) = body_start.find("</td>") else {
            break;
        };
        out.push((attrs, &body_start[..end]));
        rest = &body_start[end + 5..];
    }
    out
}

fn extract_class_attr(attrs: &str) -> Option<&str> {
    let pos = attrs.find("class=\"")?;
    let rest = &attrs[pos + 7..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&nbsp;", " ")
        .replace("&#39;", "'")
}
