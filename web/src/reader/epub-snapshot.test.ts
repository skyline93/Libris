// @vitest-environment jsdom

import { EPUB } from "foliate-js/epub.js";
import { describe, expect, it } from "vitest";

const CONTAINER = `<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>`;

const OPF = `<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" unique-identifier="BookID" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Snapshot</dc:title>
    <dc:creator>Author</dc:creator>
    <dc:language>en</dc:language>
    <dc:identifier id="BookID">urn:uuid:12345678-0000-0000-0000-000000000000</dc:identifier>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/>
    <item id="c2" href="c2.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="c1"/>
    <itemref idref="c2"/>
  </spine>
</package>`;

const NAV = `<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
  <head><title>Contents</title></head>
  <body>
    <nav epub:type="toc">
      <ol>
        <li><a href="c1.xhtml">One</a></li>
        <li><a href="c2.xhtml">Two</a></li>
      </ol>
    </nav>
    <nav epub:type="landmarks">
      <ol><li><a href="c1.xhtml" epub:type="bodymatter">Start</a></li></ol>
    </nav>
  </body>
</html>`;

const FILES: Record<string, string> = {
  "META-INF/container.xml": CONTAINER,
  "OEBPS/content.opf": OPF,
  "OEBPS/nav.xhtml": NAV,
  "OEBPS/c1.xhtml": '<html xmlns="http://www.w3.org/1999/xhtml"><body><p>One</p></body></html>',
  "OEBPS/c2.xhtml": '<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Two</p></body></html>',
};

function fakeLoader() {
  const reads: string[] = [];
  return {
    reads,
    loader: {
      loadText: async (name: string) => {
        reads.push(name);
        return FILES[name] ?? null;
      },
      loadBlob: async () => new Blob(),
      getSize: () => 0,
      sha1: async () => new Uint8Array(20),
    },
  };
}

const sectionFields = (book: {
  sections: {
    id: string;
    cfi: string;
    linear?: string;
    size: number;
    pageSpread?: string;
  }[];
}) =>
  book.sections.map(({ id, cfi, linear, size, pageSpread }) => ({
    id,
    cfi,
    linear,
    size,
    pageSpread,
  }));

describe("EPUB snapshot", () => {
  it("restores the parsed book without reading package or navigation files", async () => {
    const first = fakeLoader();
    const parsed = await new EPUB(first.loader).init({ takeSnapshot: true });
    expect(typeof parsed.snapshot).toBe("string");
    expect(first.reads.length).toBeGreaterThan(1);

    const again = fakeLoader();
    const restored = await new EPUB(again.loader).init({ snapshot: parsed.snapshot });
    expect(again.reads).toEqual([]);

    expect(restored.metadata).toEqual(parsed.metadata);
    expect(restored.rendition).toEqual(parsed.rendition);
    expect(restored.media).toEqual(parsed.media);
    expect(restored.dir).toEqual(parsed.dir);
    expect(restored.toc).toEqual(parsed.toc);
    expect(restored.pageList).toEqual(parsed.pageList);
    expect(restored.landmarks).toEqual(parsed.landmarks);
    expect(sectionFields(restored)).toEqual(sectionFields(parsed));

    for (const [index, section] of parsed.sections.entries()) {
      const location = section.cfi.replace(/\)$/, "!/4/2:0)");
      expect(restored.resolveCFI(location).index).toBe(index);
      expect(parsed.resolveCFI(location).index).toBe(index);
    }
    for (const item of parsed.toc ?? []) {
      expect(restored.resolveHref(item.href)?.index).toBe(parsed.resolveHref(item.href)?.index);
    }
  });

  it("parses again when the snapshot is unusable", async () => {
    const { loader, reads } = fakeLoader();
    const book = await new EPUB(loader).init({ snapshot: '{"version":0}' });
    expect(reads).toContain("META-INF/container.xml");
    expect(book.metadata?.title).toBe("Snapshot");
  });

  it("does not take a snapshot unless asked", async () => {
    const { loader } = fakeLoader();
    const book = await new EPUB(loader).init();
    expect(book.snapshot).toBeUndefined();
  });
});
