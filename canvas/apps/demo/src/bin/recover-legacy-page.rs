//! Deliberately separate from notebook open: this recovers exact legacy JSON,
//! without treating oversized notebooks as safe interactive documents.
use std::{
    fs::{self, OpenOptions},
    io,
    path::Path,
    process::ExitCode,
};

use std::{collections::BTreeMap, io::Read};

use canvas_core::{notebook::{Notebook, PageId, PageLayout}, Document, Editor, Object, ObjectLifetime};
use rusqlite::{Connection, OpenFlags, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{value::RawValue, Value};

type Result<T> = canvas_core::Result<T>;

fn legacy_format(tx: &Transaction<'_>) -> Result<i64> {
    let (version, format): (i64, String) = tx.query_row(
        "SELECT version, typeof(payload) FROM document WHERE id=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if !matches!(version, 1 | 2) || format != "blob" {
        return Err("not a supported legacy single-page payload".into());
    }
    Ok(version)
}

fn extract(source: &Path, destination: &Path) -> Result<u64> {
    let mut db = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    // The metadata and streamed bytes must come from the same SQLite snapshot.
    let tx = db.transaction()?;
    legacy_format(&tx)?;
    let mut blob = tx.blob_open("main", "document", "payload", 1, true)?;
    let len = blob.len() as u64;
    if len == 0 || len > 512 * 1024 * 1024 {
        return Err("legacy payload is outside the 512 MiB recovery limit".into());
    }

    // Exclusive create: never write back into the notebook or clobber a file.
    let mut out = OpenOptions::new().write(true).create_new(true).open(destination)?;
    let result = (|| {
        let written = io::copy(&mut blob, &mut out)?;
        if written != len {
            return Err(io::Error::other("short legacy payload"));
        }
        out.sync_all()?;
        Ok(written)
    })();
    drop(out);
    if result.is_err() {
        let _ = fs::remove_file(destination);
    }
    Ok(result?)
}

// A separate readable copy is possible for the common flat ink case. Refuse
// anything that could silently sever a reference or discard an asset. The
// raw export remains available for more complex documents.
#[derive(Deserialize)]
struct LegacyPage<'a> {
    #[serde(borrow)]
    objects: Vec<&'a RawValue>,
    #[serde(flatten)]
    metadata: BTreeMap<String, Value>,
}

#[derive(Serialize)]
struct PagePart<'a> {
    objects: &'a [&'a RawValue],
    #[serde(flatten)]
    metadata: &'a BTreeMap<String, Value>,
}

// A directory beside the requested destination keeps staging on the same
// filesystem. Linking the verified file into the final name is atomic and
// fails rather than replacing an existing file.
struct StagingDirectory(std::path::PathBuf);

impl StagingDirectory {
    fn next_to(destination: &Path) -> Result<Self> {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
        let name = format!(".canvas-recovery-{}-{stamp}", std::process::id());
        let path = destination.parent().ok_or("recovery destination has no parent")?.join(name);
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for StagingDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn recover_ink_notebook(source: &Path, destination: &Path) -> Result<usize> {
    if destination.symlink_metadata().is_ok() {
        return Err("recovery output already exists".into());
    }
    let mut db = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = db.transaction()?;
    if legacy_format(&tx)? == 2 && tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM assets)", [], |r| r.get::<_, bool>(0),
    )? {
        return Err("legacy notebook contains assets; extract its raw page instead".into());
    }
    let mut blob = tx.blob_open("main", "document", "payload", 1, true)?;
    const SOURCE_LIMIT: usize = 128 * 1024 * 1024;
    const PART_BUDGET: usize = 24 * 1024 * 1024;
    if blob.len() > SOURCE_LIMIT {
        return Err("legacy payload exceeds the 128 MiB notebook recovery limit".into());
    }
    let mut json = Vec::with_capacity(blob.len());
    blob.read_to_end(&mut json)?;
    let page: LegacyPage<'_> = serde_json::from_slice(&json)?;
    if page.metadata.keys().any(|key| !matches!(key.as_str(),
        "next_id" | "layers" | "measurement" | "named_palette" | "paint_catalog"))
        || !page.metadata.get("layers").and_then(Value::as_array).is_some_and(|layers|
            layers.iter().all(|l| l.get("frame").is_none_or(Value::is_null)))
        || page.objects.is_empty()
    {
        return Err("only a nonempty flat ink notebook can be split safely".into());
    }
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut size = 0;
    for (i, raw) in page.objects.iter().enumerate() {
        let o: Object = serde_json::from_str(raw.get())?;
        if o.type_id != canvas_ink::TYPE || o.schema != 1
            || !o.resources.is_empty() || o.attachment.is_some() || !o.geometry_bindings.is_empty()
            || o.remove_with_geometry_source || o.lifetime != ObjectLifetime::Independent
            || o.intersection.is_some() || o.region_source.is_some() || o.path_source.is_some()
            || o.geometry_unavailable || o.layout_base.is_some() || o.construction.is_some()
        {
            return Err("legacy notebook contains objects that cannot safely be split; extract its raw page instead".into());
        }
        let bytes = raw.get().len() + 1;
        if bytes > PART_BUDGET {
            return Err("single object exceeds the recovery part budget".into());
        }
        if size + bytes > PART_BUDGET {
            ranges.push(start..i);
            start = i;
            size = 0;
        }
        size += bytes;
    }
    ranges.push(start..page.objects.len());
    let layout = PageLayout::default();
    let staging = StagingDirectory::next_to(destination)?;
    let staged_file = staging.0.join("recovered.canvas");
    let notebook = Notebook::create(&staged_file, layout)?;
    {
        let mut active = PageId::FIRST;
        for (i, range) in ranges.iter().enumerate() {
            let part = PagePart { metadata: &page.metadata, objects: &page.objects[range.clone()] };
            let document: Document = serde_json::from_slice(&serde_json::to_vec(&part)?)?;
            let editor = Editor::new(document, canvas_standard::development_contributions()?)?;
            if i == 0 {
                notebook.save_active(active, editor.document())?;
            } else {
                active = notebook.append_page_with_document(active, None, layout, editor.document().clone())?.info.id;
            }
        }
        if active != PageId::FIRST {
            notebook.switch_page(active, None, PageId::FIRST)?;
        }
        let reopened = Notebook::open(&staged_file)?;
        let catalog = reopened.catalog()?;
        if catalog.active != PageId::FIRST || catalog.pages.len() != ranges.len() {
            return Err("reopened recovery notebook has a different page catalog".into());
        }
        for (info, range) in catalog.pages.iter().zip(&ranges) {
            if reopened.load_page(info.id)?.document.objects().len() != range.len() {
                return Err("reopened page differs from its recovery part".into());
            }
        }
    }
    fs::hard_link(&staged_file, destination)?;
    Ok(ranges.len())
}

fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let result = match args.as_slice() {
        [source, destination] => extract(Path::new(source), Path::new(destination)).map(|bytes|
            format!("Extracted {bytes} bytes. Keep the original notebook for its embedded assets.")),
        [option, source, destination] if option == "--split-flat-ink" =>
            recover_ink_notebook(Path::new(source), Path::new(destination)).map(|pages|
                format!("Recovered a separate {pages}-page notebook. Ink on separate pages no longer overlays.")),
        _ => {
            eprintln!("Usage: recover-legacy-page INPUT.canvas NEW-OUTPUT.json\n       recover-legacy-page --split-flat-ink INPUT.canvas NEW-OUTPUT.canvas");
            return ExitCode::FAILURE;
        }
    };
    match result {
        Ok(message) => { println!("{message}"); ExitCode::SUCCESS }
        Err(error) => { eprintln!("Could not recover legacy page: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    struct RemoveDir<'a>(&'a Path);
    impl Drop for RemoveDir<'_> {
        fn drop(&mut self) { let _ = fs::remove_dir_all(self.0); }
    }

    #[test]
    fn streams_oversized_legacy_payload_without_mutating_source_or_destination() {
        let dir = std::env::temp_dir().join(format!("canvas-recover-page-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let _cleanup = RemoveDir(&dir);
        let source = dir.join("old.canvas");
        let output = dir.join("page.json");
        let size = 64 * 1024 * 1024 + 1;
        let db = Connection::open(&source).unwrap();
        db.execute_batch("CREATE TABLE document (id INTEGER PRIMARY KEY, version INTEGER, payload BLOB);").unwrap();
        db.execute("INSERT INTO document VALUES (1, 2, zeroblob(?1))", [size]).unwrap();
        drop(db);
        // Distinct markers at both ends prove the entire value was transferred.
        let db = Connection::open(&source).unwrap();
        let mut blob = db.blob_open("main", "document", "payload", 1, false).unwrap();
        blob.write_at(b"AB", 0).unwrap();
        blob.write_at(b"YZ", size as usize - 2).unwrap();
        drop(blob);
        drop(db);
        assert!(canvas_core::load(&source).is_err());
        assert_eq!(extract(&source, &output).unwrap(), size);
        assert!(extract(&source, &output).is_err());
        assert!(extract(&source, &source).is_err());
        let mut file = fs::File::open(output).unwrap();
        let mut mark = [0; 2];
        file.read_exact(&mut mark).unwrap();
        assert_eq!(&mark, b"AB");
        use std::io::{Seek, SeekFrom};
        file.seek(SeekFrom::End(-2)).unwrap();
        file.read_exact(&mut mark).unwrap();
        assert_eq!(&mark, b"YZ");
        assert_eq!(file.metadata().unwrap().len(), size);
        assert!(canvas_core::load(&source).is_err());
    }

    #[test]
    fn oversized_ordinary_ink_recovers_as_a_readable_notebook() {
        use std::io::Write;
        let temp = std::env::temp_dir();
        let dir = temp.join(format!("canvas-recover-ink-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let _cleanup = RemoveDir(&dir);
        let source = dir.join("old.canvas");
        let output = dir.join("new.canvas");
        let payload = serde_json::json!({
            "samples": (0..256).map(|i| serde_json::json!({
                "position": {"x": i as f64 + 0.0123456789, "y": i as f64 + 0.2345678901},
                "pressure": 0.625
            })).collect::<Vec<_>>(),
            "width": 4.0
        });
        let encoded_payload = payload.to_string();
        let mut bytes = br#"{"next_id":9999,"layers":[{"id":0,"name":"Ink","visible":true,"locked":false}],"objects":["#.to_vec();
        let mut id = 0;
        while bytes.len() <= 64 * 1024 * 1024 {
            if id != 0 { bytes.push(b','); }
            id += 1;
            write!(bytes, r#"{{"id":{id},"layer":0,"type_id":"{}","schema":1,"transform":[1.0,0.0,0.0,1.0,0.0,0.0],"payload":{encoded_payload}}}"#, canvas_ink::TYPE).unwrap();
        }
        bytes.extend_from_slice(b"]}");
        let db = Connection::open(&source).unwrap();
        db.execute_batch("CREATE TABLE document (id INTEGER PRIMARY KEY, version INTEGER, payload BLOB); CREATE TABLE assets(id INTEGER PRIMARY KEY);").unwrap();
        db.execute("INSERT INTO document VALUES (1, 2, ?1)", [bytes.as_slice()]).unwrap();
        drop(db);
        drop(bytes);

        assert!(canvas_core::load(&source).is_err());
        let pages = recover_ink_notebook(&source, &output).unwrap();
        assert!(pages >= 3);
        assert!(recover_ink_notebook(&source, &output).is_err());
        assert!(canvas_core::load(&source).is_err());
        let notebook = Notebook::open(output).unwrap();
        let mut next = 1;
        for info in notebook.catalog().unwrap().pages {
            let page = notebook.load_page(info.id).unwrap();
            assert_eq!(page.document.layers()[0].name, "Ink");
            for object in page.document.objects() {
                assert_eq!(object.id, next);
                assert_eq!(*object.payload, payload);
                next += 1;
            }
        }
        assert_eq!(next, id + 1);
    }

}
