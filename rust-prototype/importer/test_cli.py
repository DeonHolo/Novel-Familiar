"""Self-contained local acceptance: own short text only. Does not touch library or write book data to stdout."""
from io import BytesIO
import hashlib, json, os, pathlib, subprocess, sys, tempfile, zipfile

BIN = pathlib.Path(__file__).resolve().parents[1] / "target" / "release" / ("reader-import.exe" if os.name == "nt" else "reader-import")
META = '''<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OPS/book.opf"/></rootfiles></container>'''
OPF = '''<package><metadata><title>Paper Telescope</title><creator>A. Sample</creator><meta name="cover" content="art"/></metadata><manifest>
<item id="z" href="a%20one.xhtml" media-type="application/xhtml+xml"/><item id="a" href="b.xhtml" media-type="application/xhtml+xml"/>
<item id="art" href="art.jpg" media-type="image/jpeg"/><item id="n" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest>
<spine><itemref idref="a"/><itemref idref="z"/></spine></package>'''
NCX = '''<ncx><navMap><navPoint><navLabel><text>Outside</text></navLabel><content src="b.xhtml"/></navPoint><navPoint><navLabel><text>Inside</text></navLabel><content src="a%20one.xhtml#p"/></navPoint></navMap></ncx>'''

def make_epub(extra=None, manifest=OPF):
    b=BytesIO()
    with zipfile.ZipFile(b,"w") as z:
        z.writestr("mimetype","application/epub+zip",compress_type=zipfile.ZIP_STORED)
        z.writestr("META-INF/container.xml",META)
        z.writestr("OPS/book.opf",manifest)
        z.writestr("OPS/toc.ncx",NCX)
        z.writestr("OPS/b.xhtml",'<html><body><h1>Outside</h1><p>A strip of <em>blue</em> paper.</p><p>It <b>folds</b>.</p></body></html>')
        z.writestr("OPS/a one.xhtml",'<html><body><p>Stars inside.</p><p hidden>not visible</p><script>no script text</script></body></html>')
        z.writestr("OPS/art.jpg",bytes.fromhex("ffd8ffe000104a46494600ffd9"))
        for p,v in (extra or {}).items():
            z.writestr(p,v)
    return b.getvalue()

def make_pdf(text=True):
    d=bytearray(b"%PDF-1.4\n"); offsets=[0]
    stream=b"BT /F1 12 Tf 36 770 Td (The fold opens.) Tj ET" if text else b""
    objects=[b"<< /Type /Catalog /Pages 2 0 R >>",b"<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 5 0 R >> >> /Contents 6 0 R >>",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",b"<< /Length "+str(len(stream)).encode()+b" >>\nstream\n"+stream+b"\nendstream",
        b"<< /Title (Paper Telescope) /Author (A. Sample) >>"]
    for i,obj in enumerate(objects,1):
        offsets.append(len(d));d+=f"{i} 0 obj\n".encode()+obj+b"\nendobj\n"
    start=len(d);d+=f"xref\n0 {len(offsets)}\n0000000000 65535 f \n".encode()
    for off in offsets[1:]:
        d+=f"{off:010d} 00000 n \n".encode()
    d+=f"trailer\n<< /Size {len(offsets)} /Root 1 0 R /Info 7 0 R >>\nstartxref\n{start}\n%%EOF\n".encode()
    return bytes(d)

def make_title_split():
    b=BytesIO()
    with zipfile.ZipFile(b,'w') as z:
        z.writestr("mimetype","application/epub+zip",compress_type=zipfile.ZIP_STORED)
        z.writestr("META-INF/container.xml",META)
        z.writestr("OPS/book.opf",OPF)
        z.writestr("OPS/toc.ncx",NCX.replace("Outside","Chapter 1: Paper").replace("Inside","Chapter 1 | Paper"))
        z.writestr("OPS/b.xhtml","<body><h1>Chapter 1: Paper</h1></body>")
        z.writestr("OPS/a one.xhtml","<body><h1>Chapter 1 | Paper</h1><p>A small paper telescope sits open on the table.</p><p>The child returns with a folded blue map and places it down carefully.</p></body>")
        z.writestr("OPS/art.jpg", bytes.fromhex("ffd8ffe000104a46494600ffd9"))
    return b.getvalue()

def run():
    checks=0
    def check(ok):
        nonlocal checks
        checks+=1
        if not ok: raise AssertionError(f"failed check {checks}")
    with tempfile.TemporaryDirectory(prefix="reader-import-own-fixture-") as td:
        file=pathlib.Path(td)/"opaque.upload"
        def cli(fmt,data,valid=True):
            file.write_bytes(data)
            p=subprocess.run([BIN,fmt,file,f"sample.{fmt}"],capture_output=True,timeout=60,check=False)
            check((p.returncode==0)==valid)
            if not valid:
                check(not p.stdout and p.stderr and len(p.stderr)<200)
                return p.stderr.decode().strip()
            return json.loads(p.stdout)
        source=make_epub()
        b=cli("epub",source)
        check(b["schema"]==1 and b["title"]=="Paper Telescope" and b["author"]=="A. Sample")
        check(b["edition"]==b["id"]==hashlib.sha256(source).hexdigest())
        check(b["format"]=="EPUB" and b["cover"].startswith("data:image/jpeg;base64,"))
        check([c["title"] for c in b["chapters"]]==["Outside","Inside"])
        check([p["text"] for p in b["chapters"][0]["paragraphs"]]==["A strip of blue paper.","It folds."])
        check([p["text"] for p in b["chapters"][1]["paragraphs"]]==["Stars inside."])
        check(cli("epub",source)==b)
        split=cli("epub",make_title_split())
        first,actual=split["chapters"]
        check(split["importer_revision"]==2)
        check(first["role"]=="title_page" and first["title"].endswith("Title page") and first["paragraphs"]==[{"id":"p00001","text":"Chapter 1: Paper"}])
        check(actual["role"]=="narrative" and split["start_chapter_id"]==actual["id"])
        check(actual["title"]=="Chapter 1 | Paper" and len(actual["paragraphs"])==2)
        cli("epub",b"Not a book.",False)
        check("rotected" in cli("epub",make_epub({"META-INF/encryption.xml":"<encryption/>"}),False))
        check("spine" in cli("epub",make_epub(manifest=OPF.replace('idref="z"','idref="missing"')),False))
        cli("pdf",source,False)
        p=cli("pdf",make_pdf())
        check(p["format"]=="PDF" and p["title"]=="Paper Telescope")
        check([c["id"] for c in p["chapters"]]==["page-00001","page-00002"])
        check(p["chapters"][0]["paragraphs"]==[])
        check(all(c["role"]=="page" for c in p["chapters"]) and "start_chapter_id" not in p)
        check(p["chapters"][1]["paragraphs"]==[{"id":"p00001","text":"The fold opens."}])
        check(p["warnings"] and any("1 of 2" in s for s in p["warnings"]))
        check("OCR" in cli("pdf",make_pdf(False),False))
    print(f"{checks} assertions passed, public synthetic EPUB and PDF; no private files read.")
if __name__=="__main__":run()