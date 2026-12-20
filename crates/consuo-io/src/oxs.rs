use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use consuo_core::{
    Backstitch, HalfGridPoint, PaletteEntry, PaletteIndex, Project, StitchCell, ThreadId,
    parse_hex_rgb, rgb_to_hex,
};
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, Event};
use quick_xml::{Reader, Writer};

/// Exports a `Project` to Open Cross Stitch (`.oxs`) XML format.
pub fn export_oxs(project: &Project, path: &Path) -> Result<()> {
    let xml = export_oxs_string(project)?;
    fs::write(path, xml).with_context(|| format!("failed to write OXS file {}", path.display()))?;
    Ok(())
}

pub fn export_oxs_string(project: &Project) -> Result<String> {
    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
    writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))?;

    let mut chart = BytesStart::new("chart");
    chart.push_attribute(("version", "1.0"));
    writer.write_event(Event::Start(chart))?;

    // <properties>
    let mut props = BytesStart::new("properties");
    props.push_attribute(("oxsversion", "1.0"));
    props.push_attribute(("software", "Consuo"));
    props.push_attribute(("charttitle", project.title.as_str()));
    props.push_attribute(("author", project.author.as_str()));
    let w_s = project.width.to_string();
    let h_s = project.height.to_string();
    let spi_s = (project.fabric.stitches_per_inch().round() as u32).to_string();
    props.push_attribute(("chartwidth", w_s.as_str()));
    props.push_attribute(("chartheight", h_s.as_str()));
    props.push_attribute(("stitchesperinch", spi_s.as_str()));
    writer.write_event(Event::Empty(props))?;

    // <palette>
    writer.write_event(Event::Start(BytesStart::new("palette")))?;
    for (idx, entry) in project.palette.iter().enumerate() {
        let mut item = BytesStart::new("palette_item");
        let idx_s = (idx + 1).to_string();
        let hex = rgb_to_hex(entry.rgb);
        let hex_bare = hex.trim_start_matches('#');
        let strands_s = entry.full_strands.to_string();
        let bs_strands_s = entry.backstitch_strands.to_string();
        let sym_s = entry.symbol.to_string();
        let number_s = format!("DMC {}", entry.thread_id.code);

        item.push_attribute(("index", idx_s.as_str()));
        item.push_attribute(("number", number_s.as_str()));
        item.push_attribute(("name", entry.name.as_str()));
        item.push_attribute(("color", hex_bare));
        item.push_attribute(("strands", strands_s.as_str()));
        item.push_attribute(("bsstrands", bs_strands_s.as_str()));
        item.push_attribute(("symbol", sym_s.as_str()));
        writer.write_event(Event::Empty(item))?;
    }
    writer.write_event(Event::End(BytesEnd::new("palette")))?;

    // <fullstitches>
    writer.write_event(Event::Start(BytesStart::new("fullstitches")))?;
    let composite = project.composite_grid();
    for y in 0..project.height {
        for x in 0..project.width {
            if let StitchCell::Full(pal) = composite[(y * project.width + x) as usize] {
                let mut st = BytesStart::new("stitch");
                let xs = x.to_string();
                let ys = y.to_string();
                let ps = (pal + 1).to_string();
                st.push_attribute(("x", xs.as_str()));
                st.push_attribute(("y", ys.as_str()));
                st.push_attribute(("palindex", ps.as_str()));
                if project.progress.is_completed(x, y) {
                    st.push_attribute(("marked", "true"));
                }
                writer.write_event(Event::Empty(st))?;
            }
        }
    }
    writer.write_event(Event::End(BytesEnd::new("fullstitches")))?;

    // <backstitches>
    writer.write_event(Event::Start(BytesStart::new("backstitches")))?;
    for bs in project.visible_backstitches() {
        let mut el = BytesStart::new("backstitch");
        let x1 = format!("{:.1}", bs.start.x as f32 * 0.5);
        let y1 = format!("{:.1}", bs.start.y as f32 * 0.5);
        let x2 = format!("{:.1}", bs.end.x as f32 * 0.5);
        let y2 = format!("{:.1}", bs.end.y as f32 * 0.5);
        let ps = (bs.palette_index + 1).to_string();
        let ss = bs.strands.to_string();
        el.push_attribute(("x1", x1.as_str()));
        el.push_attribute(("y1", y1.as_str()));
        el.push_attribute(("x2", x2.as_str()));
        el.push_attribute(("y2", y2.as_str()));
        el.push_attribute(("palindex", ps.as_str()));
        el.push_attribute(("strands", ss.as_str()));
        writer.write_event(Event::Empty(el))?;
    }
    writer.write_event(Event::End(BytesEnd::new("backstitches")))?;

    writer.write_event(Event::End(BytesEnd::new("chart")))?;
    let bytes = writer.into_inner();
    String::from_utf8(bytes).context("OXS XML is not valid UTF-8")
}

pub fn import_oxs(path: &Path) -> Result<Project> {
    let xml =
        fs::read_to_string(path).with_context(|| format!("failed to read OXS {}", path.display()))?;
    import_oxs_str(&xml)
}

pub fn import_oxs_str(xml: &str) -> Result<Project> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut title = "Imported OXS".to_string();
    let mut author = String::new();
    let mut width = 50u32;
    let mut height = 50u32;
    let mut spi = 14u8;

    let mut palette_entries: Vec<(usize, PaletteEntry)> = Vec::new();
    let mut stitches: Vec<(u32, u32, usize, bool)> = Vec::new();
    let mut backstitches: Vec<(HalfGridPoint, HalfGridPoint, usize, u8)> = Vec::new();

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_lowercase();
                let mut attrs = std::collections::HashMap::new();
                for attr in e.attributes().flatten() {
                    let k = String::from_utf8_lossy(attr.key.as_ref()).to_lowercase();
                    let v = attr.unescape_value().unwrap_or_default().into_owned();
                    attrs.insert(k, v);
                }
                match tag.as_str() {
                    "properties" => {
                        if let Some(t) = attrs.get("charttitle") {
                            if !t.is_empty() {
                                title = t.clone();
                            }
                        }
                        if let Some(a) = attrs.get("author") {
                            author = a.clone();
                        }
                        if let Some(w) = attrs.get("chartwidth").and_then(|s| s.parse().ok()) {
                            width = w;
                        }
                        if let Some(h) = attrs.get("chartheight").and_then(|s| s.parse().ok()) {
                            height = h;
                        }
                        if let Some(s) = attrs.get("stitchesperinch").and_then(|s| s.parse().ok()) {
                            spi = s;
                        }
                    }
                    "palette_item" => {
                        let idx: usize = attrs
                            .get("index")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(palette_entries.len() + 1);
                        let raw_num = attrs.get("number").cloned().unwrap_or_default();
                        let code = raw_num
                            .strip_prefix("DMC ")
                            .or_else(|| raw_num.strip_prefix("dmc "))
                            .unwrap_or(&raw_num)
                            .trim()
                            .to_string();
                        let name = attrs.get("name").cloned().unwrap_or_else(|| code.clone());
                        let rgb = attrs
                            .get("color")
                            .and_then(|c| parse_hex_rgb(c))
                            .unwrap_or([128, 128, 128]);
                        let strands = attrs
                            .get("strands")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(2);
                        let bs_strands = attrs
                            .get("bsstrands")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(1);
                        let symbol = attrs
                            .get("symbol")
                            .and_then(|s| s.chars().next())
                            .unwrap_or('●');

                        palette_entries.push((
                            idx,
                            PaletteEntry {
                                thread_id: ThreadId::dmc(code),
                                name,
                                rgb,
                                symbol,
                                full_strands: strands,
                                backstitch_strands: bs_strands,
                            },
                        ));
                    }
                    "stitch" => {
                        if let (Some(x), Some(y), Some(pal)) = (
                            attrs.get("x").and_then(|s| s.parse::<u32>().ok()),
                            attrs.get("y").and_then(|s| s.parse::<u32>().ok()),
                            attrs.get("palindex").and_then(|s| s.parse::<usize>().ok()),
                        ) {
                            let marked = attrs
                                .get("marked")
                                .map(|m| m.eq_ignore_ascii_case("true") || m == "1")
                                .unwrap_or(false);
                            stitches.push((x, y, pal, marked));
                        }
                    }
                    "backstitch" => {
                        if let (Some(x1), Some(y1), Some(x2), Some(y2), Some(pal)) = (
                            attrs.get("x1").and_then(|s| s.parse::<f32>().ok()),
                            attrs.get("y1").and_then(|s| s.parse::<f32>().ok()),
                            attrs.get("x2").and_then(|s| s.parse::<f32>().ok()),
                            attrs.get("y2").and_then(|s| s.parse::<f32>().ok()),
                            attrs.get("palindex").and_then(|s| s.parse::<usize>().ok()),
                        ) {
                            let strands = attrs
                                .get("strands")
                                .and_then(|s| s.parse().ok())
                                .unwrap_or(1);
                            let p1 = HalfGridPoint::new(
                                (x1 * 2.0).round().max(0.0) as u32,
                                (y1 * 2.0).round().max(0.0) as u32,
                            );
                            let p2 = HalfGridPoint::new(
                                (x2 * 2.0).round().max(0.0) as u32,
                                (y2 * 2.0).round().max(0.0) as u32,
                            );
                            backstitches.push((p1, p2, pal, strands));
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(err).context("failed to parse OXS XML"),
            _ => {}
        }
        buf.clear();
    }

    let mut project = Project::new(title, width, height);
    project.author = author;
    project.fabric.count = spi;

    palette_entries.sort_by_key(|(idx, _)| *idx);
    let mut oxs_to_local = std::collections::HashMap::new();
    for (oxs_idx, entry) in palette_entries {
        let local_idx = project.palette.len() as PaletteIndex;
        project.palette.push(entry);
        oxs_to_local.insert(oxs_idx, local_idx);
    }

    for (x, y, oxs_pal, marked) in stitches {
        if project.in_bounds(x, y) {
            if let Some(&local_pal) = oxs_to_local.get(&oxs_pal) {
                let idx = project.cell_index(x, y);
                project.layers[0].cells[idx] = StitchCell::Full(local_pal);
                if marked {
                    project.progress.set_completed(x, y, true);
                }
            }
        }
    }

    for (p1, p2, oxs_pal, strands) in backstitches {
        if let Some(&local_pal) = oxs_to_local.get(&oxs_pal) {
            project.layers[0]
                .backstitches
                .push(Backstitch::new(p1, p2, local_pal, strands));
        }
    }

    Ok(project)
}
