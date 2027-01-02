#!/usr/bin/env python3
"""Makes one small file of each kind a person brings from a Windows PC.

    python3 tests/windows-files.py FOLDER

tests/image-test.sh copies them into the virtual PC, where they are opened the
way a double-click opens them. The Office documents are written here by hand,
so that it is not LibreOffice reading what LibreOffice wrote. The programs, the
installer and the disc image are added by tests/image-test.sh.
"""

import sys
import zipfile
from pathlib import Path

XML = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PACKAGE = "http://schemas.openxmlformats.org/package/2006"
MAIN = "application/vnd.openxmlformats-officedocument."
DRAWING = "http://schemas.openxmlformats.org/drawingml/2006/main"


def crlf(text):
    return text.replace("\n", "\r\n").encode("cp1252")


def rels(*targets):
    return XML + f'<Relationships xmlns="{PACKAGE}/relationships">' + "".join(
        f'<Relationship Id="rId{i}" Type="{OFFICE}/{kind}" Target="{target}"/>' for i, (kind, target) in enumerate(targets, 1)) + "</Relationships>"


def office(path, main, kinds, parts):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", XML + f'<Types xmlns="{PACKAGE}/content-types">'
                   '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                   '<Default Extension="xml" ContentType="application/xml"/>' + "".join(
                       f'<Override PartName="/{name}" ContentType="{MAIN}{kind}+xml"/>' for name, kind in kinds.items()) + "</Types>")
        z.writestr("_rels/.rels", rels(("officeDocument", main)))
        for name, text in parts.items():
            z.writestr(name, text if text.startswith("<?xml") else XML + text)


def main(folder):
    folder.mkdir(parents=True, exist_ok=True)

    # Each script leaves a file beside itself
    (folder / "set up (1).bat").write_bytes(crlf("@echo off\necho written by a batch file> from-bat.txt\n"))
    (folder / "this & that.CMD").write_bytes(crlf("@echo off\necho written by a command file> from-cmd.txt\n"))
    (folder / "script.vbs").write_bytes(crlf(
        'Set files = CreateObject("Scripting.FileSystemObject")\nSet out = files.CreateTextFile("from-vbs.txt")\n'
        'out.WriteLine "written by a VBScript"\nout.Close\n'))
    (folder / "setting.reg").write_bytes(("\ufeff" + 'Windows Registry Editor Version 5.00\r\n\r\n'
                                          '[HKEY_CURRENT_USER\\Software\\ReimeiTest]\r\n"Works"="yes"\r\n').encode("utf-16-le"))
    (folder / "web page.url").write_bytes(crlf("[InternetShortcut]\nURL=https://example.com/\n"))
    (folder / "broken download.exe").write_bytes(b"<html><body>404 Not Found</body></html>")
    (folder / "notes.txt").write_bytes(crlf("Notes from Notepad\n"))
    (folder / "letter.rtf").write_bytes(rb"{\rtf1\ansi{\fonttbl{\f0 Calibri;}}\f0 Written in WordPad}")

    word = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
    office(folder / "letter.docx", "word/document.xml", {"word/document.xml": "wordprocessingml.document.main"}, {
        "word/document.xml": f'<w:document xmlns:w="{word}"><w:body>'
        '<w:p><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="48"/></w:rPr><w:t>Written in Word</w:t></w:r></w:p>'
        '<w:p><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/></w:rPr><w:t>This document came from a Windows PC.</w:t></w:r></w:p>'
        "</w:body></w:document>"})

    sheet = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
    office(folder / "budget.xlsx", "xl/workbook.xml", {
        "xl/workbook.xml": "spreadsheetml.sheet.main", "xl/worksheets/sheet1.xml": "spreadsheetml.worksheet"}, {
        "xl/workbook.xml": f'<workbook xmlns="{sheet}" xmlns:r="{OFFICE}"><sheets><sheet name="Budget" sheetId="1" r:id="rId1"/></sheets></workbook>',
        "xl/_rels/workbook.xml.rels": rels(("worksheet", "worksheets/sheet1.xml")),
        "xl/worksheets/sheet1.xml": f'<worksheet xmlns="{sheet}"><sheetData><row r="1">'
        '<c r="A1" t="inlineStr"><is><t>Written in Excel</t></is></c><c r="B1"><v>40</v></c><c r="C1"><f>B1+2</f></c></row></sheetData></worksheet>'})

    slides = "http://schemas.openxmlformats.org/presentationml/2006/main"
    shape = ('<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{}</p:spTree></p:cSld>')
    text = ('<p:sp><p:nvSpPr><p:cNvPr id="2" name="Text"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr>'
            '<a:xfrm><a:off x="900000" y="900000"/><a:ext cx="7000000" cy="1500000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>'
            '<p:txBody><a:bodyPr/><a:p><a:r><a:rPr sz="4400"/><a:t>Written in PowerPoint</a:t></a:r></a:p></p:txBody></p:sp>')
    names = f'xmlns:p="{slides}" xmlns:a="{DRAWING}" xmlns:r="{OFFICE}"'
    colours = 'bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" ' + " ".join(f'accent{i}="accent{i}"' for i in range(1, 7)) + ' hlink="hlink" folHlink="folHlink"'
    office(folder / "talk.pptx", "ppt/presentation.xml", {
        "ppt/presentation.xml": "presentationml.presentation.main", "ppt/slides/slide1.xml": "presentationml.slide",
        "ppt/slideLayouts/slideLayout1.xml": "presentationml.slideLayout", "ppt/slideMasters/slideMaster1.xml": "presentationml.slideMaster"}, {
        "ppt/presentation.xml": f'<p:presentation {names}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>'
        '<p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst><p:sldSz cx="9144000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>',
        "ppt/_rels/presentation.xml.rels": rels(("slideMaster", "slideMasters/slideMaster1.xml"), ("slide", "slides/slide1.xml")),
        "ppt/slides/slide1.xml": f"<p:sld {names}>{shape.format(text)}</p:sld>",
        "ppt/slides/_rels/slide1.xml.rels": rels(("slideLayout", "../slideLayouts/slideLayout1.xml")),
        "ppt/slideLayouts/slideLayout1.xml": f"<p:sldLayout {names}>{shape.format('')}</p:sldLayout>",
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels": rels(("slideMaster", "../slideMasters/slideMaster1.xml")),
        "ppt/slideMasters/slideMaster1.xml": f"<p:sldMaster {names}>{shape.format('')}<p:clrMap {colours}/>"
        '<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>',
        "ppt/slideMasters/_rels/slideMaster1.xml.rels": rels(("slideLayout", "../slideLayouts/slideLayout1.xml"))})


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(Path(sys.argv[1]))
