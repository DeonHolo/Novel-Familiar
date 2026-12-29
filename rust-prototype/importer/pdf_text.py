"""Narrow offline adapter for text-layer PDFs. No OCR, attachments, scripts, URLs, or decryption."""
import json
import logging
import re
import sys
from io import BytesIO

logging.disable(logging.CRITICAL)
try:
    from pypdf import PdfReader
except ImportError:
    raise SystemExit(80)

MAX_PAGES = 6000
MAX_TEXT = 24 * 1024 * 1024
MAX_PARAGRAPHS = 275000


def page_paragraphs(text):
    """Keep blank lines; use conservative line groups, not guesses about narrative chapters."""
    text = text.replace("\r\n", "\n").replace("\r", "\n").replace("\x00", "")
    blocks = re.split(r"\n[^\S\n]*\n+", text)
    result = []
    for block in blocks:
        lines = []
        chars = 0
        for raw in block.splitlines():
            line = " ".join("".join(c for c in raw if c.isprintable() or c.isspace()).split())
            if not line:
                continue
            # A page of undifferentiated hard-wrapped text can still have several reading anchors.
            # Stay on line boundaries, preferably near a sentence ending; never invent words.
            if lines and (chars >= 1300 or (chars >= 540 and lines[-1].rstrip('”’"\'').endswith((".", "?", "!")))):
                result.append(" ".join(lines))
                lines = []
                chars = 0
            lines.append(line)
            chars += len(line) + 1
        if lines:
            result.append(" ".join(lines))
    return result


def main():
    source = sys.stdin.buffer.read(40*1024*1024+1)
    if len(source)>40*1024*1024:
        return 82
    reader = PdfReader(BytesIO(source), strict=False)
    if reader.is_encrypted:
        return 81
    if not (0 < len(reader.pages) <= MAX_PAGES):
        return 82
    md = reader.metadata or {}
    title = str(md.get("/Title") or "")[:400]
    author = str(md.get("/Author") or "")[:400]
    empty = unreadable = total = count = 0
    pages = []
    # Display outline labels only when a real destination exists; page IDs remain physical-page based.
    labels = {}
    def walk(items, depth=0):
        if depth > 24:
            return
        for item in items:
            if isinstance(item,list):
                walk(item,depth+1)
            elif len(labels) < MAX_PAGES:
                try:
                    number=reader.get_destination_page_number(item)
                    if isinstance(number,int) and 0 <= number < len(reader.pages):
                        name=" ".join(str(getattr(item,"title","") or "").split())[:140]
                        if name:
                            labels.setdefault(number,name)
                except Exception:
                    pass
    try:
        walk(reader.outline)
    except Exception:
        pass
    for idx, page in enumerate(reader.pages):
        try:
            text = page.extract_text() or ""
        except Exception:
            unreadable += 1
            text = ""
        if len(text) > 2*1024*1024:
            return 82
        pars=page_paragraphs(text)
        total+=sum(len(t.encode("utf-8")) for t in pars)
        count+=len(pars)
        if total>MAX_TEXT or count>MAX_PARAGRAPHS:
            return 82
        if not pars:
            empty+=1
        label=f"Page {idx+1}"
        if idx in labels:
            label += " · " + labels[idx]
        pages.append({"label":label,"paragraphs":pars})
    if not total:
        return 83
    warnings=["PDF text reflow uses physical page anchors. Columns, line breaks, illustrations and layout may differ from the original."]
    if empty:
        warnings.append(f"{empty} of {len(pages)} pages have no extracted text. Images are not OCR'd.")
    if unreadable:
        warnings.append(f"Text extraction failed on {unreadable} pages; they remain at their original page numbers.")
    out=json.dumps({"title":title,"author":author,"pages":pages,"warning":warnings},ensure_ascii=False,separators=(",",":")).encode("utf-8")
    if len(out)>64*1024*1024:
        return 82
    sys.stdout.buffer.write(out)
    return 0

try:
    raise SystemExit(main())
except Exception:
    raise SystemExit(84)