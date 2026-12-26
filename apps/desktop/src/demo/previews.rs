//! Files that are no text, made up like the rest.

use crucible_proto::Content;
use rune::Tx;

use crate::app::App;
use crate::link::News;
use crate::others::Thing;

/// A file that is in no project.
pub const OUTSIDE: &str =
    if cfg!(windows) { "C:/Users/user/Downloads/notes.md" } else { "/home/user/Downloads/notes.md" };

/// Opens a file with these bytes.
pub fn open(app: &mut App, name: &str, bytes: &[u8]) {
    super::files(app, None);
    // Its full path, since the folder of the thread is made up.
    let path = kept(name, bytes).to_string_lossy().replace('\\', "/");
    app.open_file(&path, None, &mut Tx::default());
    let content = Content::Binary { bytes: bytes.len() as u64, version: "1".into() };
    app.hear(News::File(app.open.expect("just opened"), path, 0, Ok(content)));
}

/// A text in Markdown that names other files.
pub fn plan(image: &str) -> String {
    let image = image.replace('\\', "/");
    format!(
        "---\ntitle: Structure\nstatus: draft\n---\n\n# Structure\n\nThe [writer](../src/log/writer.rs) collects \
         lines, the [client](../src/net/client.rs#L12) sends them. More on [the web](https://example.com).\n\n\
         ![How the parts fit together](<{image}>)\n\n## Still to do\n\n- [x] Flush at the end\n- [ ] Rotate by \
         size\n- [ ] Say when the disk is full\n"
    )
}

/// A drawing that is written as text.
pub fn drawing(app: &mut App) {
    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="160" viewBox="0 0 320 160">
  <rect x="10" y="50" width="110" height="60" rx="10" fill="#2563eb"/>
  <rect x="200" y="50" width="110" height="60" rx="10" fill="#16a34a"/>
  <path d="M120 80 H190 M180 72 L190 80 L180 88" fill="none" stroke="#888" stroke-width="3"/>
  <text x="65" y="85" fill="white" font-size="16" text-anchor="middle">Writer</text>
  <text x="255" y="85" fill="white" font-size="16" text-anchor="middle">Server</text>
</svg>
"##;
    super::files(app, None);
    let path = kept("parts.svg", SVG.as_bytes());
    app.pictures.start(std::sync::Arc::new(|| {}));
    let _ = app.pictures.large(&path, "1").map(|it| it.wait().is_ok());
    let path = path.to_string_lossy().replace('\\', "/");
    app.open_file(&path, None, &mut Tx::default());
    let content = Content::Text { text: SVG.into(), version: "1".into() };
    app.hear(News::File(app.open.expect("just opened"), path, 0, Ok(content)));
}

/// A thread on another computer, whose files are brought here once they are needed.
pub fn afar(app: &mut App) {
    super::files(app, None);
    super::machines(app);
    let thread = app.open.expect("just opened");
    app.others.homes.put(Thing::Thread(thread), &"anna@server".into());
    app.state.threads.get_mut(&thread).expect("it is open").workdir = "/srv/code/api".into();
    // Nothing is written there unless something is fetched.
    let own = format!("crucible-demo-afar-{:?}", std::thread::current().id());
    app.afar.start(&std::env::temp_dir().join(own));
}

/// Opens a file of that thread, and says how it is on its way.
pub fn open_afar(app: &mut App, name: &str) -> String {
    app.open_file(name, None, &mut Tx::default());
    let content = Content::Binary { bytes: 1, version: "1".into() };
    app.hear(News::File(app.open.expect("just opened"), name.into(), 0, Ok(content)));
    let whole = app.whole_path(name);
    let _ = app.here(&whole, Some("1"), crate::afar::OPENED);
    whole
}

/// The film of the demo, a few seconds of slowly moving color.
pub const FILM: &[u8] = include_bytes!("film.mp4");

/// Where a file with these bytes is.
pub fn kept(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("crucible-demo-{name}"));
    // Others may read it at this moment, so it is only ever there as a whole.
    if std::fs::read(&path).ok().as_deref() != Some(bytes) {
        let part = path.with_extension(format!("{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::write(&part, bytes).and_then(|()| std::fs::rename(&part, &path));
    }
    path
}

/// So many seconds of silence.
pub fn silence(seconds: u32) -> Vec<u8> {
    const RATE: u32 = 8000;
    let long = seconds * RATE;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + long).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    // Not packed, one channel, a byte for each sample.
    bytes.extend([1_u16, 1].map(u16::to_le_bytes).concat());
    bytes.extend([RATE, RATE].map(u32::to_le_bytes).concat());
    bytes.extend([1_u16, 8].map(u16::to_le_bytes).concat());
    bytes.extend(b"data");
    bytes.extend(long.to_le_bytes());
    bytes.resize(bytes.len() + long as usize, 128);
    bytes
}

/// A document with a line of text on each of its pages.
pub fn document(pages: usize) -> Vec<u8> {
    let kids: Vec<_> = (0..pages).map(|it| format!("{} 0 R", 4 + it * 2)).collect();
    let mut parts = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {pages} >>", kids.join(" ")),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    for page in 1..=pages {
        let content = parts.len() + 2;
        parts.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {content} 0 R \
             /Resources << /Font << /F1 3 0 R >> >> >>"
        ));
        let drawn = format!("BT /F1 28 Tf 72 700 Td (Quarterly report, page {page}) Tj ET 72 660 468 2 re f");
        parts.push(format!("<< /Length {} >>\nstream\n{drawn}\nendstream", drawn.len()));
    }
    let mut written = "%PDF-1.4\n".to_owned();
    let places: Vec<_> = parts
        .iter()
        .enumerate()
        .map(|(at, part)| {
            let place = written.len();
            written.push_str(&format!("{} 0 obj\n{part}\nendobj\n", at + 1));
            place
        })
        .collect();
    let table = written.len();
    written.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", parts.len() + 1));
    places.iter().for_each(|it| written.push_str(&format!("{it:010} 00000 n \n")));
    written.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n",
        parts.len() + 1
    ));
    written.into_bytes()
}

/// A file that is text.
pub fn write(app: &mut App, name: &str, text: &str) {
    super::files(app, None);
    app.open_file(name, None, &mut Tx::default());
    let content = Content::Text { text: text.to_owned(), version: "1".into() };
    app.hear(News::File(app.open.expect("just opened"), name.to_owned(), 0, Ok(content)));
}

/// A notebook with each kind of cell and output.
pub fn notebook() -> String {
    let pixels: Vec<u8> = (0..160_u32 * 60).flat_map(|it| [40, (it % 160) as u8, 200, 255]).collect();
    let image = rune::ClipboardImage::from_rgba(160, 60, &pixels).expect("it has a size");
    let image = crucible_proto::Blob(image.png().to_vec());
    serde_json::json!({
        "nbformat": 4,
        "metadata": { "language_info": { "name": "python" } },
        "cells": [
            { "cell_type": "markdown", "source": ["# Frame times\n", "\n", "How long a **frame** takes on each screen."] },
            {
                "cell_type": "code",
                "source": "import statistics\n\ntimes = [4.1, 4.3, 3.9]\nprint(statistics.mean(times))",
                "outputs": [
                    { "output_type": "stream", "name": "stdout", "text": "4.1\n" },
                    { "output_type": "display_data", "data": { "image/png": image } },
                ],
            },
            {
                "cell_type": "code",
                "source": "times[7]",
                "outputs": [{
                    "output_type": "error",
                    "ename": "IndexError",
                    "evalue": "list index out of range",
                    "traceback": [
                        "\u{1b}[0;31mIndexError\u{1b}[0m: list index out of range",
                    ],
                }],
            },
        ],
    })
    .to_string()
}
