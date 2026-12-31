//! Put drawn pages of a score into a PDF.

/// The symbols for notes inside text, such as in "♩ = 120".
static MUSIC_FONT: &[u8] = include_bytes!("../assets/Leipzig.ttf");
/// A4 in points.
const PAGE: (f32, f32) = (595.28, 841.89);

/// Those of macOS and of Unicode have a box for every character. usvg looks for what one part of a line lacks, such as
/// the note of a tempo mark, and takes a font that has all of the line for the whole part.
fn remove_boxes(fonts: &mut svg2pdf::usvg::fontdb::Database) {
    let boxes = fonts.faces().filter(|f| f.post_script_name.starts_with("LastResort"));
    for id in boxes.map(|f| f.id).collect::<Vec<_>>() {
        fonts.remove_face(id);
    }
}

pub fn from_pages(pages: &[String], title: &str) -> Result<Vec<u8>, scoregen_core::message::Message> {
    let mut options = svg2pdf::usvg::Options::default();
    let fonts = options.fontdb_mut();
    fonts.load_system_fonts();
    remove_boxes(fonts);
    fonts.load_font_data(MUSIC_FONT.to_vec());
    let mut next = pdf_writer::Ref::new(1);
    let (catalog, tree) = (next.bump(), next.bump());
    let mut pdf = pdf_writer::Pdf::new();
    let mut ids = vec![];
    for page in pages {
        let drawing = svg2pdf::usvg::Tree::from_str(page, &options)
            .map_err(|e| scoregen_core::message::Message::with("error.draw-detail", e))?;
        let (chunk, drawn) = svg2pdf::to_chunk(&drawing, svg2pdf::ConversionOptions::default())
            .map_err(|e| scoregen_core::message::Message::with("error.pdf-detail", e))?;
        let mut numbers = std::collections::HashMap::new();
        let chunk = chunk.renumber(|old| *numbers.entry(old).or_insert_with(|| next.bump()));
        let drawn = *numbers.get(&drawn).ok_or("error.pdf")?;
        let (id, content) = (next.bump(), next.bump());
        let mut entry = pdf.page(id);
        entry
            .media_box(pdf_writer::Rect::new(0.0, 0.0, PAGE.0, PAGE.1))
            .parent(tree)
            .contents(content);
        entry.resources().x_objects().pair(pdf_writer::Name(b"S"), drawn);
        // Writes the page into the file.
        drop(entry);
        let mut drawing = pdf_writer::Content::new();
        drawing
            .transform([PAGE.0, 0.0, 0.0, PAGE.1, 0.0, 0.0])
            .x_object(pdf_writer::Name(b"S"));
        pdf.stream(content, &drawing.finish());
        pdf.extend(&chunk);
        ids.push(id);
    }
    let mut info = pdf.document_info(next.bump());
    info.title(pdf_writer::TextStr(title));
    info.creator(pdf_writer::TextStr("pianosh"));
    drop(info);
    pdf.catalog(catalog).pages(tree);
    let count = i32::try_from(ids.len()).map_err(|e| scoregen_core::message::Message::with("error.other", e))?;
    pdf.pages(tree).kids(ids).count(count);
    Ok(pdf.finish())
}

#[cfg(test)]
mod tests {
    #[test]
    fn fonts_that_only_have_boxes_are_left_out() {
        let mut fonts = svg2pdf::usvg::fontdb::Database::new();
        fonts.load_font_data(super::MUSIC_FONT.to_vec());
        let music = fonts.faces().next().unwrap().clone();
        for name in ["LastResort", "LastResort-Regular"] {
            let mut boxes = music.clone();
            boxes.post_script_name = name.to_string();
            fonts.push_face_info(boxes);
        }
        super::remove_boxes(&mut fonts);
        assert!(fonts.faces().map(|f| f.id).eq([music.id]));
    }
}
