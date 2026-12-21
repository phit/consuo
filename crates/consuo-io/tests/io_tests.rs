use std::path::Path;

use consuo_core::{Backstitch, DmcLine, HalfGridPoint, Project, Stash, StitchCell, ThreadId};
use consuo_io::{
    ImageImportOptions, PdfExportOptions, PsdImportOptions, StashStore, export_oxs_string,
    export_pdf_bytes, import_dmc_html_into_stash, import_oxs_str, import_psd_bytes,
    import_rgba_image, load_project, save_project,
};
use image::{Rgba, RgbaImage};
use tempfile::tempdir;

#[test]
fn native_consuo_svg_round_trip_with_layers_and_reference() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("heart.consuo.svg");

    let mut project = Project::new("Little Heart", 12, 12);
    let red = project.ensure_palette_thread(ThreadId::dmc("666"));
    let idx = project.cell_index(5, 5);
    project.layers[0].cells[idx] = StitchCell::Full(red);
    project.layers[0].backstitches.push(Backstitch::new(
        HalfGridPoint::from_cell_corner(5, 5),
        HalfGridPoint::from_cell_corner(6, 6),
        red,
        1,
    ));
    project.add_layer("Outline");
    project.layers[1].opacity = 0.75;
    project.progress.set_completed(5, 5, true);

    save_project(&project, &path).unwrap();
    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(raw.contains("<svg "));
    assert!(raw.contains("<rect "));
    assert!(raw.contains("<line "));
    assert!(raw.contains("id=\"consuo-data\""));

    let loaded = load_project(&path).unwrap();
    assert_eq!(loaded.title, "Little Heart");
    assert_eq!(loaded.layers.len(), 2);
    assert!((loaded.layers[1].opacity - 0.75).abs() < 1e-4);
    assert_eq!(loaded.composite_cell(5, 5), StitchCell::Full(red));
    assert_eq!(loaded.visible_backstitches().len(), 1);
    assert!(loaded.progress.is_completed(5, 5));
}

#[test]
fn dmc_html_imports_all_610_threads_and_506_owned_into_sqlite() {
    let dmc_html = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("docs")
        .join("samples")
        .join("DMC.html");
    if !dmc_html.exists() {
        return;
    }

    let mut stash = Stash::new();
    let report = import_dmc_html_into_stash(&dmc_html, &mut stash).unwrap();

    assert_eq!(report.total_threads_parsed, 610);
    assert_eq!(report.owned_threads_imported, 506);
    assert_eq!(stash.owned_count(), 506);

    // Verify Cotton Blanc and Etoile Blanc are both owned without colliding
    assert!(stash.is_owned(&ThreadId::dmc_line(DmcLine::StrandedCotton, "Blanc")));
    assert!(stash.is_owned(&ThreadId::dmc_line(DmcLine::Etoile, "Blanc")));
    assert!(stash.is_owned(&ThreadId::dmc("310")));

    // Persist to SQLite and reload
    let mut store = StashStore::open_in_memory().unwrap();
    store.save_stash(&stash).unwrap();
    let reloaded = store.load_stash().unwrap();
    assert_eq!(reloaded.owned_count(), 506);
    assert!(reloaded.is_owned(&ThreadId::dmc_line(DmcLine::Etoile, "C820")));
}

#[test]
fn png_pixel_art_import_maps_to_dmc() {
    let mut img = RgbaImage::new(2, 2);
    img.put_pixel(0, 0, Rgba([0, 0, 0, 255]));       // Pure black -> DMC 310
    img.put_pixel(1, 0, Rgba([0, 0, 0, 0]));         // Transparent -> Empty
    img.put_pixel(0, 1, Rgba([255, 255, 255, 255])); // White -> Blanc/B5200
    img.put_pixel(1, 1, Rgba([0, 0, 0, 255]));

    let opts = ImageImportOptions::default();
    let project = import_rgba_image(&img, &opts, None);

    assert_eq!(project.width, 2);
    assert_eq!(project.height, 2);
    assert!(project.composite_cell(1, 0).is_empty());
    let black_pal = project.composite_cell(0, 0).palette_index().unwrap();
    assert_eq!(project.palette[black_pal as usize].thread_id.code, "310");
}

#[test]
fn oxs_xml_round_trip() {
    let mut project = Project::new("OXS Test", 8, 8);
    let c1 = project.ensure_palette_thread(ThreadId::dmc("310"));
    let idx = project.cell_index(2, 3);
    project.layers[0].cells[idx] = StitchCell::Full(c1);
    project.progress.set_completed(2, 3, true);
    project.layers[0].backstitches.push(Backstitch::new(
        HalfGridPoint::from_cell_corner(2, 3),
        HalfGridPoint::from_cell_corner(3, 3),
        c1,
        1,
    ));

    let xml = export_oxs_string(&project).unwrap();
    let imported = import_oxs_str(&xml).unwrap();

    assert_eq!(imported.title, "OXS Test");
    assert_eq!(imported.width, 8);
    assert_eq!(imported.height, 8);
    assert_eq!(imported.composite_cell(2, 3), StitchCell::Full(0));
    assert!(imported.progress.is_completed(2, 3));
    assert_eq!(imported.visible_backstitches().len(), 1);
}

#[test]
fn psd_layered_import_preserves_layers_and_maps_dmc() {
    use ag_psd::psd::{Layer, LayerAdditionalInfo, Psd, WriteOptions};
    use ag_psd::{PixelData, write_psd};

    let mut bg_data = vec![0u8; 4 * 4 * 4];
    // Pixel (0, 0) = pure black
    bg_data[0] = 0;
    bg_data[1] = 0;
    bg_data[2] = 0;
    bg_data[3] = 255;

    let mut top_data = vec![0u8; 4 * 4 * 4];
    // Pixel (1, 1) = pure red
    let off = (4 + 1) * 4;
    top_data[off] = 220;
    top_data[off + 1] = 20;
    top_data[off + 2] = 30;
    top_data[off + 3] = 255;

    let psd = Psd {
        width: 4.0,
        height: 4.0,
        children: Some(vec![
            Layer {
                additional_info: LayerAdditionalInfo {
                    name: Some("Base".to_string()),
                    ..Default::default()
                },
                left: Some(0.0),
                top: Some(0.0),
                right: Some(4.0),
                bottom: Some(4.0),
                canvas: Some(PixelData {
                    width: 4,
                    height: 4,
                    data: bg_data,
                }),
                ..Default::default()
            },
            Layer {
                additional_info: LayerAdditionalInfo {
                    name: Some("Highlights".to_string()),
                    ..Default::default()
                },
                left: Some(0.0),
                top: Some(0.0),
                right: Some(4.0),
                bottom: Some(4.0),
                canvas: Some(PixelData {
                    width: 4,
                    height: 4,
                    data: top_data,
                }),
                ..Default::default()
            },
        ]),
        ..Default::default()
    };

    let bytes = write_psd(&psd, &WriteOptions::default());
    let project = import_psd_bytes(&bytes, &PsdImportOptions::default(), None).unwrap();

    assert_eq!(project.width, 4);
    assert_eq!(project.height, 4);
    assert_eq!(project.layers.len(), 2);
    assert_eq!(project.layers[0].name, "Base");
    assert_eq!(project.layers[1].name, "Highlights");
    assert!(!project.composite_cell(0, 0).is_empty());
    assert!(!project.composite_cell(1, 1).is_empty());
}

#[test]
fn pdf_chart_export_produces_valid_multipage_pdf() {
    let mut project = Project::new("PDF Sampler", 60, 40);
    let c1 = project.ensure_palette_thread(ThreadId::dmc("310"));
    let c2 = project.ensure_palette_thread(ThreadId::dmc("666"));
    for x in 0..60 {
        let idx = project.cell_index(x, 10);
        project.layers[0].cells[idx] = StitchCell::Full(if x % 2 == 0 { c1 } else { c2 });
    }
    project.layers[0].backstitches.push(Backstitch::new(
        HalfGridPoint::from_cell_corner(0, 10),
        HalfGridPoint::from_cell_corner(10, 10),
        c1,
        1,
    ));

    let pdf_bytes = export_pdf_bytes(&project, &PdfExportOptions::default()).unwrap();
    assert!(pdf_bytes.starts_with(b"%PDF-"));
    assert!(pdf_bytes.len() > 2000);
}

#[test]
fn png_import_respects_max_colors_and_dithering() {
    let mut img = RgbaImage::new(4, 2);
    // 4 distinct colors, with black & red repeated more often
    for x in 0..4 {
        img.put_pixel(x, 0, Rgba([0, 0, 0, 255]));
    }
    img.put_pixel(0, 1, Rgba([220, 20, 30, 255]));
    img.put_pixel(1, 1, Rgba([220, 20, 30, 255]));
    img.put_pixel(2, 1, Rgba([20, 180, 40, 255]));
    img.put_pixel(3, 1, Rgba([20, 40, 220, 255]));

    let opts = ImageImportOptions {
        max_colors: Some(2),
        dither: true,
        ..Default::default()
    };
    let project = import_rgba_image(&img, &opts, None);
    assert!(project.palette.len() <= 2);
}

#[test]
fn real_sample_psd_imports_cleanly() {
    let psd_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("docs")
        .join("samples")
        .join("larissa city box gift.psd");
    if !psd_path.exists() {
        return;
    }
    let project =
        consuo_io::import_psd_file(&psd_path, &PsdImportOptions::default(), None).unwrap();
    println!(
        "PSD: {}x{}, {} layers, {} DMC colors",
        project.width,
        project.height,
        project.layers.len(),
        project.palette.len()
    );
    for (i, layer) in project.layers.iter().enumerate() {
        let non_empty = layer.cells.iter().filter(|c| !c.is_empty()).count();
        println!(
            "  Layer {}: '{}' visible={} opacity={:.2} stitches={}",
            i, layer.name, layer.visible, layer.opacity, non_empty
        );
    }
    assert!(project.width > 0 && project.height > 0);
    assert!(!project.layers.is_empty());
}

#[test]
fn real_sample_pattern_keeper_pdf_imports_cleanly() {
    let samples_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("docs")
        .join("samples");
    let pdf_path = samples_dir.join("JunimosFourSeasonsPK.pdf");
    if !pdf_path.exists() {
        return;
    }
    let project = consuo_io::import_pattern_keeper_pdf(&pdf_path).unwrap();
    let total_stitches = project.layers[0]
        .cells
        .iter()
        .filter(|c| !c.is_empty())
        .count();
    println!(
        "PK PDF: {}x{}, {} DMC colors, {} stitches",
        project.width,
        project.height,
        project.palette.len(),
        total_stitches
    );
    assert_eq!(project.width, 140);
    assert_eq!(project.height, 140);
    assert!(project.palette.len() >= 50);
    assert!(total_stitches > 10_000);
}

#[test]
fn all_sample_pattern_keeper_pdfs_import_cleanly() {
    let samples_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("docs")
        .join("samples");
    if !samples_dir.exists() {
        return;
    }
    let mut pdfs: Vec<_> = std::fs::read_dir(&samples_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("pdf"))
                .unwrap_or(false)
        })
        .collect();
    pdfs.sort();

    let mut failures = Vec::new();
    for pdf in &pdfs {
        let name = pdf.file_name().unwrap().to_string_lossy();
        match consuo_io::import_pattern_keeper_pdf(pdf) {
            Ok(project) => {
                let stitches = project.layers[0]
                    .cells
                    .iter()
                    .filter(|c| !c.is_empty())
                    .count();
                println!(
                    "OK   {name}: {}x{}, {} DMC colors, {} stitches",
                    project.width,
                    project.height,
                    project.palette.len(),
                    stitches
                );
            }
            Err(err) => {
                println!("FAIL {name}: {err}");
                failures.push(format!("{name}: {err}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "Some sample PDFs failed to import:\n{}",
        failures.join("\n")
    );
}
