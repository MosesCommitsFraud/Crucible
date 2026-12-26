use std::io::Write as _;

use flate2::Compression;
use flate2::write::DeflateEncoder;

use super::*;

/// An archive as an Office program writes it, with every second file packed.
fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    let (mut bytes, mut list) = (Vec::new(), Vec::new());
    for (at, (name, text)) in files.iter().enumerate() {
        let packed = if at % 2 == 0 {
            text.as_bytes().to_vec()
        } else {
            let mut packer = DeflateEncoder::new(Vec::new(), Compression::default());
            packer.write_all(text.as_bytes()).unwrap();
            packer.finish().unwrap()
        };
        let how = if at % 2 == 0 { 0_u16 } else { 8 };
        let long = |it: usize| (it as u32).to_le_bytes();
        let head = bytes.len();
        // How it is packed, when, the sum of it, how long it is packed and unpacked, and how long its name is.
        let about = [
            &how.to_le_bytes()[..],
            &[0; 8],
            &long(packed.len()),
            &long(text.len()),
            &(name.len() as u16).to_le_bytes(),
            &[0; 2],
        ]
        .concat();
        bytes.extend([&b"PK\x03\x04\x14\x00\x00\x00"[..], &about, name.as_bytes(), &packed].concat());
        let own =
            [&b"PK\x01\x02\x14\x00\x14\x00\x00\x00"[..], &about, &[0; 10], &long(head), name.as_bytes()];
        list.extend(own.concat());
    }
    let count = (files.len() as u16).to_le_bytes();
    let from = (bytes.len() as u32).to_le_bytes();
    let long = (list.len() as u32).to_le_bytes();
    let end = [&b"PK\x05\x06"[..], &[0; 4], &count, &count, &long, &from, &[0; 2]].concat();
    [bytes, list, end].concat()
}

fn read(name: &str, bytes: &[u8]) -> Option<String> {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    text(&path)
}

const LINKS: &str = r#"<Relationships><Relationship Id="r2" Target="/ppt/slides/slide1.xml"/>
    <Relationship Id="r1" Target="slides/slide2.xml"/><Relationship Id="s1" Target="worksheets/a.xml"/></Relationships>"#;

#[test]
fn a_letter_is_read_with_its_tables_and_notes() {
    let document = r#"<w:document><w:body><w:p><w:pPr><w:tabs><w:tab w:val="left"/><w:tab/></w:tabs></w:pPr><w:r><w:t>Hello </w:t></w:r><w:r><w:t>you &amp; me</w:t><w:tab/><w:t>x</w:t></w:r></w:p>
        <w:p/><w:p/><w:p/><w:moveFrom><w:r><w:t>gone</w:t></w:r></w:moveFrom><w:p><w:r><w:instrText>PAGE</w:instrText></w:r></w:p>
        <w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
        </w:body></w:document>"#;
    let notes = "<w:footnotes><w:p><w:t>1</w:t></w:p></w:footnotes>";
    let file = archive(&[
        ("[Content_Types].xml", ""),
        ("word/document.xml", document),
        ("word/footnotes.xml", notes),
    ]);
    assert_eq!(read("a.DOCX", &file).unwrap(), "Hello you & me\tx\n\na \tb\n\n1");
}

#[test]
fn a_table_keeps_its_columns_and_says_dates() {
    let book = r#"<workbook><sheets><sheet name="Costs" sheetId="1" r:id="s1"/></sheets></workbook>"#;
    let sheet = r#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c></row>
        <row r="2"><c r="A2" s="1"><v>45351</v></c><c r="B2"><f>1+1</f><v>2</v></c><c r="C2" t="inlineStr"><is><t>in
 it</t></is></c><c r="D2" t="b"><v>1</v></c><c r="E2"/></row></sheetData></worksheet>"#;
    let shared = "<sst><si><t>Day</t></si><si><r><t>No</t></r><r><t>te</t></r><rPh><t>x</t></rPh></si></sst>";
    let styles = r#"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="yyyy"/></numFmts><cellStyleXfs><xf/></cellStyleXfs>
        <cellXfs><xf numFmtId="0"/><xf numFmtId="164"/></cellXfs></styleSheet>"#;
    let file = archive(&[
        ("xl/workbook.xml", book),
        ("xl/_rels/workbook.xml.rels", LINKS),
        ("xl/worksheets/a.xml", sheet),
        ("xl/sharedStrings.xml", shared),
        ("xl/styles.xml", styles),
    ]);
    assert_eq!(read("a.xlsx", &file).unwrap(), "# Costs\n\nDay\t\tNote\n2024-02-29\t2\tin it\tTRUE");
}

#[test]
fn slides_come_in_their_order_with_their_notes() {
    let show = r#"<p:presentation><p:sldIdLst><p:sldId id="256" r:id="r1"/><p:sldId id="257" r:id="r2"/></p:sldIdLst></p:presentation>"#;
    let slide = |said| format!("<p:sld><a:p><a:r><a:t>{said}</a:t></a:r></a:p></p:sld>");
    let notes = r#"<Relationships><Relationship Id="r1" Target="../notesSlides/n1.xml"/></Relationships>"#;
    let file = archive(&[
        ("ppt/presentation.xml", show),
        ("ppt/_rels/presentation.xml.rels", LINKS),
        ("ppt/slides/slide1.xml", &slide("last")),
        ("ppt/slides/slide2.xml", &slide("first")),
        ("ppt/slides/_rels/slide2.xml.rels", notes),
        ("ppt/notesSlides/n1.xml", &slide("say it")),
    ]);
    assert_eq!(read("a.pptx", &file).unwrap(), "# Slide 1\n\nfirst\n\nNotes:\nsay it\n\n# Slide 2\n\nlast");
}

#[test]
fn files_of_libreoffice_are_read_too() {
    let content = r#"<office:body><text:tracked-changes><text:p>gone</text:p></text:tracked-changes><text:h>Title</text:h>
        <text:p>a<text:s text:c="2"/>b<text:line-break/>c</text:p><table:table table:name="T"><table:table-row
        table:number-rows-repeated="2"><table:table-cell><text:p>1</text:p></table:table-cell><table:table-cell
        table:number-columns-repeated="2"/><table:table-cell><text:p>2</text:p></table:table-cell><table:table-cell
        table:number-columns-repeated="16000"/></table:table-row></table:table></office:body>"#;
    let file = archive(&[("mimetype", "x"), ("content.xml", content)]);
    assert_eq!(read("a.odt", &file).unwrap(), "Title\na  b\nc\n\n# T\n\n1\t\t\t2\n1\t\t\t2");
}

#[test]
fn a_book_is_read_in_its_order() {
    let list = r#"<package><manifest><item id="b" href="two.xhtml"/><item id="a" href="part%201.xhtml"/></manifest>
        <spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#;
    let first =
        "<html><head><title>no</title></head><body><h1>One</h1><p>it <b>is</b>\n so.</p></body></html>";
    let file = archive(&[
        ("META-INF/container.xml", r#"<container><rootfile full-path="in/list.opf"/></container>"#),
        ("in/list.opf", list),
        ("in/part 1.xhtml", first),
        ("in/two.xhtml", "<p>Two</p>"),
    ]);
    assert_eq!(read("a.epub", &file).unwrap(), "One\n\nit is so.\n\nTwo");
}

#[test]
fn what_is_none_is_only_named() {
    let whole = archive(&[("word/document.xml", "<w:t>x</w:t>")]);
    assert!(read("a.docx", &whole).is_some());
    for cut in 0..whole.len() {
        read("a.docx", &whole[..cut]);
        let mut broken = whole.clone();
        broken[cut] = 0xff;
        read("a.docx", &broken);
    }
    assert_eq!(read("a.docx", b"no archive"), None);
    let locked = archive(&[("mimetype", "x"), ("content.xml", "\u{1}k<office:body><text:p>x")]);
    assert_eq!(read("a.odt", &locked), None);
    let mut locked = whole.clone();
    let list = locked.windows(4).position(|it| it == b"PK\x01\x02").unwrap();
    locked[list + 8] |= 1;
    assert_eq!(read("a.docx", &locked), None);
    assert_eq!(read("a.txt", &whole), None);
}

#[test]
fn a_message_says_where_the_text_is_until_the_file_changes() {
    let folder = tempfile::tempdir().unwrap();
    let kept = folder.path().join("kept");
    let path = folder.path().join("a.rtf");
    std::fs::write(&path, r"{\rtf1 Hi}").unwrap();
    let file = |path: &Path| Attachment {
        name: "a".into(),
        path: path.to_string_lossy().into_owned(),
        image: false,
    };
    let files = [file(&path), file(&folder.path().join("b.txt")), file(&folder.path().join("gone.docx"))];
    assert_eq!(told(&kept, &files), "");
    prepare(&kept, &files);
    let said = told(&kept, &files);
    let (_, text) = said.split_once(" is in ").unwrap();
    assert!(said.starts_with("\nThe text of ") && said.lines().count() == 2, "{said}");
    assert_eq!(std::fs::read_to_string(text).unwrap(), "Hi");
    std::fs::write(&path, r"{\rtf1 Hi there}").unwrap();
    assert_eq!(told(&kept, &files), "");
}
