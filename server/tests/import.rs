//! Import pipeline tests against a minimal, generated EPUB.

use std::io::Write;
use std::path::PathBuf;

use axum::body::Body;
use libris_server::books::{book_path, cover_path, import};
use libris_server::config::Config;
use libris_server::error::AppError;
use libris_server::state::AppState;
use tempfile::TempDir;
use zip::CompressionMethod;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const CONTAINER: &str = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

const OPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:12345678-1234-1234-1234-123456789abc</dc:identifier>
    <dc:title>Test Book</dc:title>
    <dc:creator>Ada Lovelace</dc:creator>
    <dc:language>en</dc:language>
    <dc:publisher>Example Press</dc:publisher>
    <dc:date>2024-05-01</dc:date>
    <meta property="dcterms:modified">2024-05-01T00:00:00Z</meta>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover" href="cover.jpg" media-type="image/jpeg" properties="cover-image"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
</package>"#;

const NAV: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
  <head><title>Contents</title></head>
  <body><nav epub:type="toc"><ol><li><a href="ch1.xhtml">Chapter One</a></li></ol></nav></body>
</html>"#;

const CHAPTER: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>One</title></head>
<body><p>It was a dark and stormy night.</p></body></html>"#;

/// Build a minimal but valid EPUB 3 file.
fn fixture_epub() -> Vec<u8> {
    let cursor = std::io::Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(cursor);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("mimetype", stored).expect("mimetype entry");
    zip.write_all(b"application/epub+zip").expect("mimetype");
    for (name, body) in [
        ("META-INF/container.xml", CONTAINER),
        ("OEBPS/content.opf", OPF),
        ("OEBPS/nav.xhtml", NAV),
        ("OEBPS/ch1.xhtml", CHAPTER),
    ] {
        zip.start_file(name, deflated).expect("entry");
        zip.write_all(body.as_bytes()).expect("write entry");
    }
    zip.start_file("OEBPS/cover.jpg", deflated)
        .expect("cover entry");
    zip.write_all(b"\xff\xd8\xff\xe0not-a-real-jpeg")
        .expect("cover");

    zip.finish().expect("finish").into_inner()
}

fn state(dir: &TempDir) -> AppState {
    let mut config = Config {
        data_dir: dir.path().to_path_buf(),
        bind: "127.0.0.1:0".parse().expect("addr"),
        web_dir: PathBuf::from("missing"),
        max_upload_mb: 16,
    };
    config.data_dir = dir.path().to_path_buf();
    AppState::new(config).expect("state")
}

#[tokio::test]
async fn imports_an_epub_and_stores_its_files() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let bytes = fixture_epub();

    let imported = import::import(&state, Body::from(bytes.clone()), "Fallback".to_owned())
        .await
        .expect("import");

    assert!(imported.created);
    assert_eq!(imported.book.title, "Test Book");
    assert_eq!(imported.book.authors, vec!["Ada Lovelace".to_owned()]);
    assert_eq!(imported.book.cover_ext.as_deref(), Some("jpg"));

    let conn = state.db.conn().expect("conn");
    let detail = libris_server::books::repo::get(&conn, &imported.book.id)
        .expect("query")
        .expect("book");
    assert_eq!(detail.publisher.as_deref(), Some("Example Press"));
    assert_eq!(detail.section_count, 1);
    assert_eq!(detail.toc.len(), 1);
    assert_eq!(detail.toc[0].label, "Chapter One");

    assert!(book_path(&state.config.data_dir, &detail.file_hash).is_file());
    assert!(cover_path(&state.config.data_dir, &detail.file_hash, "jpg").is_file());

    let again = import::import(&state, Body::from(bytes), "Fallback".to_owned())
        .await
        .expect("second import");
    assert!(!again.created);
    assert_eq!(again.book.id, imported.book.id);
}

#[tokio::test]
async fn rejects_a_file_that_is_not_an_epub() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);

    let error = import::import(&state, Body::from(b"plain text".to_vec()), "x".to_owned())
        .await
        .expect_err("must reject");
    assert!(matches!(error, AppError::Request { status, .. } if status == 415));
}

#[tokio::test]
async fn rejects_an_upload_over_the_limit() {
    let dir = TempDir::new().expect("tempdir");
    let state = state(&dir);
    let big = vec![0_u8; 20 * 1024 * 1024];

    let error = import::import(&state, Body::from(big), "x".to_owned())
        .await
        .expect_err("must reject");
    assert!(matches!(error, AppError::Request { status, .. } if status == 413));
}
