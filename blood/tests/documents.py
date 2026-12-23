"""Gives Office files to messages, and compares the texts that the daemon in Rust and the one in Blood make of them.

    python documents.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, takes about ten seconds, and ends with 1 if something differs. The folder must be empty or not there.
"""
import io
import os
import random
import sys
import threading
import zipfile
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(source, "agent.py", "exec"), space)
ROOT, thread, P = space["ROOT"], space["thread"], space["P"]
FILES = os.path.join(ROOT, "files")
LOCK = threading.Lock()


def archive(files, how=zipfile.ZIP_DEFLATED, remark=b""):
    file = io.BytesIO()
    with zipfile.ZipFile(file, "w", how) as pack:
        for name, text in files.items():
            pack.writestr(name, text)
        pack.comment = remark
    return file.getvalue()


def links(**all):
    return "<Relationships>%s</Relationships>" % "".join('<Relationship Id="%s" Target="%s"/>' % it for it in all.items())


def documents():
    letter = """<?xml version="1.0"?><w:document><w:body><w:p><w:r><w:t>Hello </w:t></w:r><w:r><w:t>you &amp; me &#x263A;</w:t><w:tab/><w:t>x</w:t></w:r></w:p>
        <w:p/><w:p/><w:p/><w:moveFrom><w:r><w:t>gone</w:t></w:r></w:moveFrom><w:p><w:r><w:instrText>PAGE</w:instrText><w:t xml:space="preserve">Grüße &nbsp; &unknown; & more</w:t><w:br/></w:r></w:p>
        <w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body></w:document>"""
    whole = archive({"[Content_Types].xml": "", "word/document.xml": letter, "word/footnotes.xml": "<w:p><w:t>1</w:t></w:p>", "word/comments.xml": "<w:p> </w:p>"}, remark=b"A remark PK\x05")
    yield "letter.docx", whole
    yield "stored.DOCX", archive({"word/document.xml": letter}, zipfile.ZIP_STORED)
    yield "wide.docx", archive({"word/document.xml": "<w:p><w:t>In UTF-16 \U0001F600</w:t></w:p>".encode("utf-16")})
    yield "wide too.docx", archive({"word/document.xml": b"\xfe\xff" + "<w:p><w:t>Grüße</w:t></w:p>".encode("utf-16-be") + b"\xd8\x00\x00"})
    yield "marked.docx", archive({"word/document.xml": b"\xef\xbb\xbf<w:p><w:t>bad \xff\xc3( here</w:t></w:p>"})
    yield "long.docx", archive({"word/document.xml": "<w:p><w:t>" + "äöü word " * 150_000 + "</w:t></w:p>"})
    yield "huge.docx", archive({"word/document.xml": "<w:p><w:t>" + "x" * 40_000_000 + "</w:t></w:p>"})
    yield "locked.docx", archive({"word/document.xml": "\x01k<w:t>x"})
    yield "none.docx", b"no archive"
    yield "empty.docx", b""
    yield "cut.docx", whole[:len(whole) // 2]
    # Not packed: of a packed one that is broken, the daemon in Rust shows what it got, and the one in Blood nothing.
    whole = archive({"[Content_Types].xml": "", "word/document.xml": letter, "word/footnotes.xml": "<w:p><w:t>1</w:t></w:p>"}, zipfile.ZIP_STORED)
    broken = random.Random(3)
    for at in range(40):
        bytes = bytearray(whole)
        for _ in range(3):
            bytes[broken.randrange(len(bytes))] = broken.randrange(256)
        yield "broken %d.docx" % at, bytes
    book = """<workbook><workbookPr date1904="%s"/><sheets><sheet name="Costs &lt;1&gt;" sheetId="1" r:id="s1"/><sheet name="Gone" r:id="s9"/><sheet name="Two" r:id="s2"/></sheets></workbook>"""
    sheet = """<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c><c t="s"><v>77</v></c></row><row r="2"><c r="A2" s="1"><v>45351</v></c><c r="B2"><f>1+1</f><v>2</v></c>
        <c r="C2" t="inlineStr"><is><t>in\n it</t></is></c><c r="D2" t="b"><v>1</v></c><c r="E2"/></row><row/><row><c s="2"><v>45351.7604</v></c><c s="1"><v>12</v></c><c s="1"><v>0.5</v></c><c s="1"><v>1e9</v></c>
        <c s="1"><v>x</v></c><c s="3"><v>3.5</v></c><c r="AA1"><v>far</v></c><c r="ZZ1"><v>too far</v></c></row></sheetData></worksheet>"""
    shared = "<sst><si><t>Day</t></si><si><r><t>No</t></r><r><t>te</t></r><rPh><t>x</t></rPh></si></sst>"
    styles = """<styleSheet><numFmts><numFmt numFmtId="164" formatCode="yyyy"/><numFmt numFmtId="165" formatCode="[Red]0.0 &quot;days&quot;"/></numFmts><cellStyleXfs><xf/></cellStyleXfs>
        <cellXfs><xf numFmtId="0"/><xf numFmtId="164"/><xf numFmtId="22"/><xf numFmtId="165"/></cellXfs></styleSheet>"""
    for name, since in (("costs.xlsx", "0"), ("since 1904.xlsx", "1")):
        yield name, archive({"xl/workbook.xml": book % since, "xl/_rels/workbook.xml.rels": links(s1="worksheets/a.xml", s2="/xl/./worksheets/../b.xml"), "xl/worksheets/a.xml": sheet,
                             "xl/b.xml": sheet.replace("45351", "3"), "xl/sharedStrings.xml": shared, "xl/styles.xml": styles})
    slide = "<p:sld><a:p><a:r><a:t>%s</a:t></a:r></a:p></p:sld>"
    yield "show.pptx", archive({
        "ppt/presentation.xml": '<p:presentation><p:sldIdLst><p:sldId id="256" r:id="r1"/><p:sldId id="258" r:id="r7"/><p:sldId id="257" r:id="r2"/></p:sldIdLst></p:presentation>',
        "ppt/_rels/presentation.xml.rels": links(r2="/ppt/slides/slide1.xml", r1="slides/slide2.xml"), "ppt/slides/slide1.xml": slide % "last", "ppt/slides/slide2.xml": slide % "first",
        "ppt/slides/_rels/slide2.xml.rels": links(r1="../notesSlides/n1.xml"), "ppt/notesSlides/n1.xml": slide % "say it"})
    content = """<office:body><text:tracked-changes><text:p>gone</text:p></text:tracked-changes><text:h>Title</text:h><text:p>a<text:s text:c="2"/>b<text:line-break/>c<text:tab/>d<text:s/>e</text:p>
        <table:table table:name="T"><table:table-row table:number-rows-repeated="2"><table:table-cell><text:p>1</text:p><text:p>more</text:p></table:table-cell><table:table-cell table:number-columns-repeated="2"/>
        <table:table-cell table:number-columns-repeated="70"><text:p>2</text:p></table:table-cell><table:table-cell table:number-columns-repeated="16000"/></table:table-row><table:table-row table:number-rows-repeated="1000000"/>
        </table:table><draw:page/><text:p>On it</text:p></office:body>"""
    for name in ("text.odt", "table.ods", "slides.odp"):
        yield name, archive({"mimetype": "x", "content.xml": content})
    yield "book.epub", archive({
        "META-INF/container.xml": '<container><rootfile full-path="in/list.opf"/></container>', "in/two.xhtml": "<p>Two</p><ul><li>a<li>b</li></ul><table><tr><td>1</td><td>2</td></tr></table>",
        "in/list.opf": '<package><manifest><item id="b" href="two.xhtml"/><item id="a" href="part%201.xhtml"/><item id="c" href="%zz%"/></manifest><spine><itemref idref="a"/><itemref idref="c"/><itemref idref="b"/></spine></package>',
        "in/part 1.xhtml": "<html><head><title>no</title></head><body><h1>One</h1><p>it <b>is</b>\n so.</p><script>x()</script><![CDATA[ a < b ]]></body></html>"})
    yield "notes.rtf", rb"""{\rtf1\ansi{\fonttbl{\f0 Arial;}}{\*\generator Word;}\uc1 \b Gr\'fc\'dfe\b0  \u8364?5 {\i a}\{b\}\par
x\tab y\u-10179?\u-8704?!\bullet \emdash\uc0\u228 z\u55357 alone\bin3 {}{ \~\_ \'80\'zz {\pict 00ff}\line end}""" + b"\x80\xe9"
    yield "cut.rtf", b"{\\rtf1 cut \\"
    yield "none.rtf", b"rtf"
    yield "plain.txt", b"text"
    yield "image.docx.png", b"text"


def story(d):
    # Both get the very same files.
    with LOCK:
        if not os.path.exists(FILES):
            os.makedirs(FILES)
            for name, data in documents():
                with open(os.path.join(FILES, name), "wb") as file:
                    file.write(data)
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    d.run(command="create_thread", id=thread(1), project=P, account="claude", workdir=d.work, mode="full")
    names = sorted(os.listdir(FILES))
    given = [{"name": it, "path": os.path.join(FILES, it)} for it in names]
    given.append({"name": "gone", "path": os.path.join(FILES, "gone.docx")})
    for at in range(0, len(given), 6):
        d.send(thread(1), "Read them", attachments=given[at:at + 6])
    folder = os.path.join(d.data, "attachments")
    for name in sorted(os.listdir(folder)):
        text = open(os.path.join(folder, name), encoding="utf-8", newline="").read()
        d.told.append((name, text if len(text) < 5000 else [len(text), text[:50], text[-50:], zlib.crc32(text.encode())]))
    d.end()


if __name__ == "__main__":
    space["main"](story)
